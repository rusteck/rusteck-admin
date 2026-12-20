import {
  type Announcements, closestCenter, DndContext, type DragEndEvent, KeyboardSensor, type Modifier, MouseSensor, type MouseSensorOptions,
  type ScreenReaderInstructions, TouchSensor, type UniqueIdentifier, useSensor, useSensors,
} from '@dnd-kit/core'
import { horizontalListSortingStrategy, SortableContext, sortableKeyboardCoordinates, useSortable } from '@dnd-kit/sortable'
import { useQueryClient } from '@tanstack/react-query'
import { ArrowRightToLine, ChevronDown, RotateCw, X, XCircle } from 'lucide-react'
import { type MouseEvent, useEffect, useRef, useState } from 'react'
import { useLocation, useNavigate } from 'react-router'
import { Button } from '@/components/ui/button'
import {
  ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuSeparator, ContextMenuTrigger,
} from '@/components/ui/context-menu'
import {
  DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { fmt, menuTitle, useT } from '@/i18n'
import { MenuIcon } from '@/lib/icons'
import { flattenMenus, useMyMenus } from '@/lib/queries'
import { cn } from '@/lib/utils'
import { useSettings } from '@/stores/settings'
import { useTabs } from '@/stores/tabs'

/** Actions shared by a tab's context menu and the bar's overflow menu. */
function useTabActions(path: string) {
  const { pathname } = useLocation()
  const navigate = useNavigate()
  const queryClient = useQueryClient()
  const { tabs, close, refresh } = useTabs()
  const closeAndGo = (paths: string[]) => {
    const next = close(paths, pathname)
    if (next) navigate(next)
  }
  const index = tabs.findIndex((t) => t.path === path)
  return {
    refresh: () => {
      refresh(path)
      queryClient.invalidateQueries()
    },
    close: () => closeAndGo([path]),
    closeOthers: () => {
      closeAndGo(tabs.filter((t) => t.path !== path).map((t) => t.path))
      if (pathname !== path) navigate(path)
    },
    closeRight: () => closeAndGo(tabs.slice(index + 1).map((t) => t.path)),
    closeAll: () => closeAndGo(tabs.map((t) => t.path)),
    hasRight: index < tabs.length - 1,
    hasOthers: tabs.length > 1,
  }
}

/** MouseSensor that only drags with the left button (middle click closes a tab). */
class LeftMouseSensor extends MouseSensor {
  static activators = [{
    eventName: 'onMouseDown' as const,
    handler: (event: MouseEvent, options: MouseSensorOptions) =>
      event.nativeEvent.button === 0 && MouseSensor.activators[0].handler(event, options),
  }]
}

/** Tabs only slide sideways while dragged. */
const horizontalOnly: Modifier = ({ transform }) => ({ ...transform, y: 0 })

/**
 * Pointer travel before a press turns into a drag, so clicks (switch tab) and the close button
 * keep working. Touch waits for a short hold instead, so swiping still scrolls the bar.
 */
const MOUSE_DRAG = { distance: 6 }
const TOUCH_DRAG = { delay: 200, tolerance: 8 }
/** Space picks up / drops, arrows move, Escape cancels; Enter stays "switch to this tab". */
const KEYBOARD_CODES = { start: ['Space'], cancel: ['Escape'], end: ['Space', 'Tab'] }

function TabItem({ path, title, icon, active }: { path: string; title: string; icon?: string | null; active: boolean }) {
  const t = useT()
  const navigate = useNavigate()
  const actions = useTabActions(path)
  const search = useTabs((s) => s.tabs.find((tab) => tab.path === path)?.search ?? '')
  const go = () => navigate(path + search)
  const button = useSettings((s) => s.tabStyle) === 'button'
  const ref = useRef<HTMLDivElement>(null)
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id: path })
  // The full title as a tooltip only when the label is cut off; otherwise it just repeats the tab.
  const [clipped, setClipped] = useState(false)
  const label = useRef<HTMLSpanElement>(null)
  const measure = () => setClipped(!!label.current && label.current.scrollWidth > label.current.clientWidth)
  useEffect(() => {
    if (active) ref.current?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }, [active])
  return (
    <ContextMenu>
      <ContextMenuTrigger
        render={
          <div
            ref={(node) => {
              ref.current = node
              setNodeRef(node)
            }}
            {...listeners}
            aria-describedby={attributes['aria-describedby']}
            role="tab"
            tabIndex={0}
            aria-selected={active}
            title={clipped ? menuTitle(t, title) : undefined}
            onPointerEnter={measure}
            onClick={go}
            onKeyDown={(e) => {
              listeners?.onKeyDown?.(e)
              if (e.key === 'Enter') go()
            }}
            style={{ transform: transform ? `translate3d(${transform.x}px, 0, 0)` : undefined, transition }}
            // Middle click closes, as in a browser.
            onAuxClick={(e) => e.button === 1 && actions.close()}
            className={cn(
              'group relative flex shrink-0 cursor-pointer touch-manipulation items-center gap-2 border text-sm transition-colors select-none focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50',
              button
                ? cn('h-8 rounded-md px-3', active
                  ? 'border-primary/30 bg-primary/10 font-medium text-primary'
                  : 'border-border bg-background text-muted-foreground hover:border-primary/30 hover:text-foreground')
                : cn('-mb-px h-9 rounded-t-lg border-b-0 px-3.5', active
                  ? 'border-border bg-background font-medium text-foreground before:absolute before:inset-x-3 before:top-0 before:h-0.5 before:rounded-full before:bg-primary'
                  : 'border-transparent text-muted-foreground hover:bg-background/60 hover:text-foreground'),
              isDragging && cn('z-10 cursor-grabbing shadow-md', !button && 'bg-background'),
            )}
          />
        }
      >
        <MenuIcon name={icon} className={cn('size-4 shrink-0', active ? 'text-primary' : 'opacity-70')} />
        <span ref={label} className="max-w-36 truncate">{menuTitle(t, title)}</span>
        <button
          type="button"
          onClick={(e) => {
            e.stopPropagation()
            actions.close()
          }}
          // A press on the close button never starts a drag.
          onMouseDown={(e) => e.stopPropagation()}
          onTouchStart={(e) => e.stopPropagation()}
          aria-label={t.layout.tabs.close}
          className={cn(
            '-mr-1 flex size-4 items-center justify-center rounded-full text-muted-foreground transition hover:bg-foreground/10 hover:text-foreground',
            !active && 'opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100',
          )}
        >
          <X className="size-3" />
        </button>
      </ContextMenuTrigger>
      <ContextMenuContent className="min-w-40">
        <ContextMenuItem onClick={actions.refresh}><RotateCw /> {t.layout.tabs.refresh}</ContextMenuItem>
        <ContextMenuSeparator />
        <ContextMenuItem onClick={actions.close}><X /> {t.layout.tabs.close}</ContextMenuItem>
        <ContextMenuItem disabled={!actions.hasOthers} onClick={actions.closeOthers}><XCircle /> {t.layout.tabs.closeOthers}</ContextMenuItem>
        <ContextMenuItem disabled={!actions.hasRight} onClick={actions.closeRight}><ArrowRightToLine /> {t.layout.tabs.closeRight}</ContextMenuItem>
        <ContextMenuItem onClick={actions.closeAll}>{t.layout.tabs.closeAll}</ContextMenuItem>
      </ContextMenuContent>
    </ContextMenu>
  )
}

/** Pages the router serves that no menu lists. */
const ROUTES_OUTSIDE_MENU = ['/profile']

/** Visited pages as tabs (right-click for more). Kept for this browser tab's session. */
export function TabsBar() {
  const t = useT()
  const { pathname } = useLocation()
  const tabs = useTabs((s) => s.tabs)
  const actions = useTabActions(pathname)
  const button = useSettings((s) => s.tabStyle) === 'button'
  const move = useTabs((s) => s.move)
  const sensors = useSensors(
    useSensor(LeftMouseSensor, { activationConstraint: MOUSE_DRAG }),
    useSensor(TouchSensor, { activationConstraint: TOUCH_DRAG }),
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates, keyboardCodes: KEYBOARD_CODES }),
  )
  const onDragEnd = ({ active, over }: DragEndEvent) => {
    if (over) move(String(active.id), String(over.id))
  }
  const name = (id: UniqueIdentifier) => menuTitle(t, tabs.find((tab) => tab.path === id)?.title ?? String(id))
  const tt = t.layout.tabs
  const accessibility = {
    screenReaderInstructions: { draggable: tt.dragHint },
    announcements: {
      onDragStart: ({ active }) => fmt(tt.dragStart, { title: name(active.id) }),
      onDragOver: ({ active, over }) => (over ? fmt(tt.dragOver, { title: name(active.id), target: name(over.id) }) : undefined),
      onDragEnd: ({ active }) => fmt(tt.dragEnd, { title: name(active.id) }),
      onDragCancel: ({ active }) => fmt(tt.dragCancel, { title: name(active.id) }),
    },
  } satisfies { screenReaderInstructions: ScreenReaderInstructions; announcements: Announcements }
  const { data: menus = [], isSuccess, isPlaceholderData } = useMyMenus()
  const icons = new Map(flattenMenus(menus).map((m) => [m.path, m.icon]))
  // Pages removed from the menu (or no longer granted) leave no stale tab behind.
  useEffect(() => {
    if (!isSuccess || isPlaceholderData) return
    const known = new Set(flattenMenus(menus).map((m) => m.path))
    const stale = useTabs.getState().tabs.filter((t) => !known.has(t.path) && !ROUTES_OUTSIDE_MENU.includes(t.path) && t.path !== pathname)
    if (stale.length) useTabs.getState().close(stale.map((t) => t.path), pathname)
  }, [isSuccess, isPlaceholderData, menus, pathname])
  return (
    <div className={cn('flex shrink-0 gap-1 border-b px-2', button ? 'h-11 items-center bg-background' : 'h-10 items-end bg-muted/40')}>
      <div role="tablist" className={cn('flex min-w-0 flex-1 overflow-x-auto [scrollbar-width:none]', button ? 'items-center gap-1.5 py-1' : 'items-end gap-0.5 pt-1.5')}>
        <DndContext sensors={sensors} collisionDetection={closestCenter} modifiers={[horizontalOnly]} accessibility={accessibility} onDragEnd={onDragEnd}>
          <SortableContext items={tabs.map((tab) => tab.path)} strategy={horizontalListSortingStrategy}>
            {tabs.map((tab) => (
              <TabItem key={tab.path} path={tab.path} title={tab.title} icon={icons.get(tab.path)} active={tab.path === pathname} />
            ))}
          </SortableContext>
        </DndContext>
      </div>
      <div className="flex h-full items-center gap-0.5">
      <Button variant="ghost" size="icon-sm" onClick={actions.refresh} aria-label={t.layout.tabs.refresh}>
        <RotateCw />
      </Button>
      <DropdownMenu>
        <DropdownMenuTrigger render={<Button variant="ghost" size="icon-sm" aria-label={t.layout.tabs.closeAll} />}>
          <ChevronDown />
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" className="min-w-40">
          <DropdownMenuItem onClick={actions.close}><X /> {t.layout.tabs.close}</DropdownMenuItem>
          <DropdownMenuItem disabled={!actions.hasOthers} onClick={actions.closeOthers}><XCircle /> {t.layout.tabs.closeOthers}</DropdownMenuItem>
          <DropdownMenuItem disabled={!actions.hasRight} onClick={actions.closeRight}><ArrowRightToLine /> {t.layout.tabs.closeRight}</DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuItem onClick={actions.closeAll}>{t.layout.tabs.closeAll}</DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      </div>
    </div>
  )
}
