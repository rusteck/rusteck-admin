import {
  type Announcements, closestCenter, DndContext, type DragEndEvent, KeyboardSensor, type Modifier, MouseSensor, type MouseSensorOptions,
  type ScreenReaderInstructions, TouchSensor, type UniqueIdentifier, useSensor, useSensors,
} from '@dnd-kit/core'
import { horizontalListSortingStrategy, SortableContext, sortableKeyboardCoordinates, useSortable } from '@dnd-kit/sortable'
import { useQueryClient } from '@tanstack/react-query'
import {
  ArrowLeftToLine, ArrowRightToLine, Check, ChevronDown, ExternalLink, Maximize2, Minimize2, Pin, PinOff, RotateCw, X, XCircle,
} from 'lucide-react'
import { type MouseEvent, useEffect, useRef, useState } from 'react'
import { useLocation, useNavigate } from 'react-router'
import { Button } from '@/components/ui/button'
import {
  ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuSeparator, ContextMenuTrigger,
} from '@/components/ui/context-menu'
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList, CommandSeparator } from '@/components/ui/command'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { fmt, menuTitle, useT } from '@/i18n'
import { MenuIcon } from '@/lib/icons'
import { flattenMenus, useMyMenus } from '@/lib/queries'
import { refreshPage } from '@/lib/refresh-page'
import { cn } from '@/lib/utils'
import { useMaximized } from '@/stores/layout'
import { useSettings } from '@/stores/settings'
import { type PageTab, useTabs } from '@/stores/tabs'
import { edgeMask, useTabScroller } from './tab-scroll'

const closable = (tabs: PageTab[]) => tabs.filter((t) => !t.pinned).map((t) => t.path)

/** Actions shared by a tab's context menu and the bar's tab list. Pinned tabs are never closed. */
function useTabActions(path: string) {
  const { pathname } = useLocation()
  const navigate = useNavigate()
  const queryClient = useQueryClient()
  const { tabs, close, pin } = useTabs()
  const { maximized, setMaximized } = useMaximized()
  const closeAndGo = (paths: string[]) => {
    const next = close(paths, pathname)
    if (next) navigate(next)
  }
  const index = tabs.findIndex((t) => t.path === path)
  const tab = tabs[index]
  const href = path + (tab?.search ?? '')
  const left = closable(tabs.slice(0, Math.max(index, 0)))
  const right = closable(tabs.slice(index + 1))
  const others = closable(tabs.filter((t) => t.path !== path))
  return {
    pinned: !!tab?.pinned,
    maximized,
    /** Refetches only this page's data; a page not on screen is opened and loads fresh. */
    refresh: () => {
      if (refreshPage(queryClient, path).length) return
      // Not mounted: mark the queries no page shows as stale (nothing refetches now), then open it.
      queryClient.invalidateQueries({ type: 'inactive', refetchType: 'none' })
      if (path !== pathname) navigate(href)
    },
    close: () => closeAndGo([path]),
    closeOthers: () => {
      closeAndGo(others)
      if (pathname !== path) navigate(href)
    },
    closeLeft: () => closeAndGo(left),
    closeRight: () => closeAndGo(right),
    closeAll: () => closeAndGo(closable(tabs)),
    togglePin: () => pin(path, !tab?.pinned),
    openInNewWindow: () => window.open(href, '_blank', 'noopener'),
    toggleMaximize: () => {
      if (!maximized && path !== pathname) navigate(href)
      setMaximized(!maximized)
    },
    canClose: !!tab && !tab.pinned,
    hasLeft: left.length > 0,
    hasRight: right.length > 0,
    hasOthers: others.length > 0,
    hasAny: closable(tabs).length > 0,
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
  const tt = t.layout.tabs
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
  const custom = useTabs((s) => s.titles[path])
  const text = custom ?? menuTitle(t, title)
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
            title={clipped ? text : undefined}
            onPointerEnter={measure}
            onClick={go}
            onKeyDown={(e) => {
              listeners?.onKeyDown?.(e)
              if (e.key === 'Enter') go()
            }}
            style={{ transform: transform ? `translate3d(${transform.x}px, 0, 0)` : undefined, transition }}
            data-pinned={actions.pinned || undefined}
            // Middle click closes, as in a browser (not a pinned tab).
            onAuxClick={(e) => e.button === 1 && actions.canClose && actions.close()}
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
        <span ref={label} className="max-w-36 truncate">{text}</span>
        <button
          type="button"
          onClick={(e) => {
            e.stopPropagation()
            if (actions.pinned) actions.togglePin()
            else actions.close()
          }}
          // A press on the close button never starts a drag.
          onMouseDown={(e) => e.stopPropagation()}
          onTouchStart={(e) => e.stopPropagation()}
          aria-label={actions.pinned ? tt.unpin : tt.close}
          title={actions.pinned ? tt.unpin : undefined}
          className={cn(
            '-mr-1 flex size-4 items-center justify-center rounded-full text-muted-foreground transition hover:bg-foreground/10 hover:text-foreground',
            !active && !actions.pinned && 'opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100',
          )}
        >
          {actions.pinned ? <Pin className="size-3 rotate-45" /> : <X className="size-3" />}
        </button>
      </ContextMenuTrigger>
      <ContextMenuContent className="min-w-44">
        <ContextMenuItem onClick={actions.refresh}><RotateCw /> {tt.refresh}</ContextMenuItem>
        <ContextMenuItem onClick={actions.togglePin}>{actions.pinned ? <><PinOff /> {tt.unpin}</> : <><Pin /> {tt.pin}</>}</ContextMenuItem>
        <ContextMenuItem onClick={actions.toggleMaximize}>
          {actions.maximized ? <><Minimize2 /> {tt.restore}</> : <><Maximize2 /> {tt.maximize}</>}
        </ContextMenuItem>
        <ContextMenuItem onClick={actions.openInNewWindow}><ExternalLink /> {tt.openInNewWindow}</ContextMenuItem>
        <ContextMenuSeparator />
        <ContextMenuItem disabled={!actions.canClose} onClick={actions.close}><X /> {tt.close}</ContextMenuItem>
        <ContextMenuItem disabled={!actions.hasOthers} onClick={actions.closeOthers}><XCircle /> {tt.closeOthers}</ContextMenuItem>
        <ContextMenuItem disabled={!actions.hasLeft} onClick={actions.closeLeft}><ArrowLeftToLine /> {tt.closeLeft}</ContextMenuItem>
        <ContextMenuItem disabled={!actions.hasRight} onClick={actions.closeRight}><ArrowRightToLine /> {tt.closeRight}</ContextMenuItem>
        <ContextMenuItem disabled={!actions.hasAny} onClick={actions.closeAll}>{tt.closeAll}</ContextMenuItem>
      </ContextMenuContent>
    </ContextMenu>
  )
}

/** Pages the router serves that no menu lists. */
const ROUTES_OUTSIDE_MENU = ['/profile']

/** Every open tab (searchable) plus the bar's actions; the way to reach tabs scrolled out of view. */
function TabList({ icons }: { icons: Map<string, string | null | undefined> }) {
  const t = useT()
  const tt = t.layout.tabs
  const navigate = useNavigate()
  const { pathname } = useLocation()
  const tabs = useTabs((s) => s.tabs)
  const titles = useTabs((s) => s.titles)
  const actions = useTabActions(pathname)
  const [open, setOpen] = useState(false)
  const run = (fn: () => void) => () => {
    setOpen(false)
    fn()
  }
  const actionItems: [string, React.ReactNode, () => void, boolean][] = [
    ['close', <><X /> {tt.close}</>, actions.close, actions.canClose],
    ['closeOthers', <><XCircle /> {tt.closeOthers}</>, actions.closeOthers, actions.hasOthers],
    ['closeLeft', <><ArrowLeftToLine /> {tt.closeLeft}</>, actions.closeLeft, actions.hasLeft],
    ['closeRight', <><ArrowRightToLine /> {tt.closeRight}</>, actions.closeRight, actions.hasRight],
    ['closeAll', <><X /> {tt.closeAll}</>, actions.closeAll, actions.hasAny],
  ]
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger render={<Button variant="ghost" size="icon-sm" aria-label={tt.list} title={tt.list} />}>
        <ChevronDown />
      </PopoverTrigger>
      <PopoverContent align="end" className="w-64 p-0">
        {/* Opens on the current tab, scrolled into view in a long list. */}
        <Command defaultValue={`tab:${pathname}`}>
          <CommandInput placeholder={tt.search} aria-label={tt.search} />
          <CommandList>
            <CommandEmpty>{tt.noResults}</CommandEmpty>
            <CommandGroup heading={tt.openTabs}>
              {tabs.map((tab) => {
                const title = titles[tab.path] ?? menuTitle(t, tab.title)
                return (
                  <CommandItem
                    key={tab.path}
                    value={`tab:${tab.path}`}
                    keywords={[title, tab.title, tab.path]}
                    onSelect={run(() => navigate(tab.path + (tab.search ?? '')))}
                  >
                    <MenuIcon name={icons.get(tab.path)} />
                    <span className="truncate">{title}</span>
                    {tab.pinned && <Pin className="ml-auto size-3 rotate-45 text-muted-foreground" aria-label={tt.pinned} />}
                    {tab.path === pathname && <Check className={cn('size-4', !tab.pinned && 'ml-auto')} />}
                  </CommandItem>
                )
              })}
            </CommandGroup>
            <CommandSeparator />
            <CommandGroup heading={tt.actions}>
              {actionItems.map(([key, label, fn, enabled]) => (
                <CommandItem key={key} value={`action:${key}`} keywords={[tt[key as 'close']]} disabled={!enabled} onSelect={run(fn)}>
                  {label}
                </CommandItem>
              ))}
            </CommandGroup>
          </CommandList>
        </Command>
      </PopoverContent>
    </Popover>
  )
}

/** Visited pages as tabs (right-click for more). Kept for this browser tab's session. */
export function TabsBar() {
  const t = useT()
  const tt = t.layout.tabs
  const { pathname } = useLocation()
  const tabs = useTabs((s) => s.tabs)
  const titles = useTabs((s) => s.titles)
  const actions = useTabActions(pathname)
  const button = useSettings((s) => s.tabStyle) === 'button'
  const move = useTabs((s) => s.move)
  const scroller = useRef<HTMLDivElement>(null)
  const edges = useTabScroller(scroller, pathname, tabs.length)
  const sensors = useSensors(
    useSensor(LeftMouseSensor, { activationConstraint: MOUSE_DRAG }),
    useSensor(TouchSensor, { activationConstraint: TOUCH_DRAG }),
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates, keyboardCodes: KEYBOARD_CODES }),
  )
  const onDragEnd = ({ active, over }: DragEndEvent) => {
    if (over) move(String(active.id), String(over.id))
  }
  const name = (id: UniqueIdentifier) => titles[String(id)] ?? menuTitle(t, tabs.find((tab) => tab.path === id)?.title ?? String(id))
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
  // Pages removed from the menu (or no longer granted) leave no stale tab behind, pinned or not.
  useEffect(() => {
    if (!isSuccess || isPlaceholderData) return
    const known = new Set(flattenMenus(menus).map((m) => m.path))
    const stale = useTabs.getState().tabs.filter((t) => !known.has(t.path) && !ROUTES_OUTSIDE_MENU.includes(t.path) && t.path !== pathname)
    if (stale.length) useTabs.getState().close(stale.map((t) => t.path), pathname, true)
  }, [isSuccess, isPlaceholderData, menus, pathname])
  const mask = edgeMask(edges)
  return (
    <div className={cn('flex shrink-0 gap-1 border-b px-2', button ? 'h-11 items-center bg-background' : 'h-10 items-end bg-muted/40')}>
      <div
        ref={scroller}
        role="tablist"
        data-overflow-left={edges.left || undefined}
        data-overflow-right={edges.right || undefined}
        style={mask ? { maskImage: mask, WebkitMaskImage: mask } : undefined}
        className={cn('flex min-w-0 flex-1 overflow-x-auto [scrollbar-width:none]', button ? 'items-center gap-1.5 py-1' : 'items-end gap-0.5 pt-1.5')}
      >
        <DndContext sensors={sensors} collisionDetection={closestCenter} modifiers={[horizontalOnly]} accessibility={accessibility} onDragEnd={onDragEnd}>
          <SortableContext items={tabs.map((tab) => tab.path)} strategy={horizontalListSortingStrategy}>
            {tabs.map((tab) => (
              <TabItem key={tab.path} path={tab.path} title={tab.title} icon={icons.get(tab.path)} active={tab.path === pathname} />
            ))}
          </SortableContext>
        </DndContext>
      </div>
      <div className="flex h-full items-center gap-0.5">
        <Button variant="ghost" size="icon-sm" onClick={actions.refresh} aria-label={tt.refresh} title={tt.refresh}>
          <RotateCw />
        </Button>
        <Button
          variant="ghost"
          size="icon-sm"
          onClick={actions.toggleMaximize}
          aria-label={actions.maximized ? tt.restore : tt.maximize}
          title={actions.maximized ? tt.restore : tt.maximize}
          aria-pressed={actions.maximized}
        >
          {actions.maximized ? <Minimize2 /> : <Maximize2 />}
        </Button>
        <TabList icons={icons} />
      </div>
    </div>
  )
}
