import {
  Keyboard, Languages, LayoutPanelLeft, Lock, LogOut, Maximize2, Minimize2, Moon, RotateCw, Settings2, Sun,
} from 'lucide-react'
import { defaultFilter } from 'cmdk'
import { useMemo, useState } from 'react'
import { useLocation, useNavigate } from 'react-router'
import {
  Command, CommandDialog, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList, CommandShortcut,
} from '@/components/ui/command'
import { fmt, LOCALES, type Locale, menuTitle, useLocale, useT } from '@/i18n'
import { useAppActions } from '@/lib/app-actions'
import { MenuIcon } from '@/lib/icons'
import { flattenMenus, isExternal, isPage, menuHref, useMyMenus } from '@/lib/queries'
import { type ShortcutId, shortcutLabel } from '@/lib/shortcuts'
import { useTheme } from '@/lib/theme'
import { centerOf } from '@/lib/theme-transition'
import type { MenuNode } from '@/lib/types'
import { useMaximized, useSettingsSheet } from '@/stores/layout'
import { useRecent } from '@/stores/recent'
import { LAYOUT_MODES, useSettings } from '@/stores/settings'

/** Pages reachable by the user, with their parent titles for grouping. */
function pages(nodes: MenuNode[], parent = ''): { node: MenuNode; group: string }[] {
  return nodes.flatMap((n) => [
    ...(isPage(n) || isExternal(n) ? [{ node: n, group: parent }] : []),
    ...pages(n.children, n.title),
  ])
}

function Shortcut({ id }: { id: ShortcutId }) {
  return <CommandShortcut className="tracking-normal">{shortcutLabel(id)}</CommandShortcut>
}

/**
 * ⌘K palette: recently visited pages and actions (theme, language, layout, lock, sign out, refresh,
 * maximize) while the search is empty, then every page. Loaded on first open.
 */
export default function CommandPalette({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const t = useT()
  const p = t.layout.palette
  const navigate = useNavigate()
  const { pathname } = useLocation()
  const { data: menus = [] } = useMyMenus()
  const recentPaths = useRecent((s) => s.paths)
  const { locale, setLocale } = useLocale()
  const { resolvedTheme } = useTheme()
  const layoutMode = useSettings((s) => s.layoutMode)
  const maximized = useMaximized((s) => s.maximized)
  const actions = useAppActions()
  const [search, setSearch] = useState('')

  const groups = useMemo(() => {
    const map = new Map<string, MenuNode[]>()
    for (const { node, group } of pages(menus)) map.set(group, [...(map.get(group) ?? []), node])
    return [...map.entries()]
  }, [menus])
  const recent = useMemo(() => {
    const byPath = new Map(flattenMenus(menus).filter(isPage).map((m) => [m.path, m]))
    return recentPaths.filter((path) => path !== pathname).flatMap((path) => byPath.get(path) ?? [])
  }, [menus, recentPaths, pathname])

  /** Closes the palette, then runs `fn` (so a theme switch animates the page, not the dialog). */
  const run = (fn: () => void) => () => {
    onOpenChange(false)
    setSearch('')
    requestAnimationFrame(fn)
  }
  const go = (m: MenuNode) =>
    run(() => (isExternal(m) ? window.open(m.link!, '_blank', 'noreferrer') : navigate(menuHref(m))))

  const pageValue = (m: MenuNode, key: string) => `${menuTitle(t, m.title)} ${m.title} ${m.path} ${key}`
  const pageItem = (m: MenuNode, key: string) => (
    <CommandItem key={key} value={pageValue(m, key)} onSelect={go(m)}>
      <MenuIcon name={m.icon} title={menuTitle(t, m.title)} />
      {menuTitle(t, m.title)}
      <span className="ml-auto truncate font-mono text-xs text-muted-foreground">{m.path}</span>
    </CommandItem>
  )
  const dark = resolvedTheme === 'dark'
  // cmdk 1.1 sorts items within a group but not the groups themselves, so the first match it selects
  // (what Enter runs) was always an action: typing "Users" opened Keyboard shortcuts. While searching,
  // groups go in order of their best match instead.
  const actionValues: string[] = []
  const action = (value: string) => (actionValues.push(value), value)
  const best = (values: string[]) => Math.max(0, ...values.map((v) => defaultFilter(v, search)))

  const actionsGroup = (
    <CommandGroup key="actions" heading={p.actions}>
      <CommandItem value={action(`${dark ? p.lightTheme : p.darkTheme} theme dark light`)} onSelect={run(() => actions.toggleTheme(...centerOf(document.querySelector('[data-theme-toggle]'))))}>
        {dark ? <Sun /> : <Moon />} {dark ? p.lightTheme : p.darkTheme}
        <Shortcut id="theme" />
      </CommandItem>
      {(Object.keys(LOCALES) as Locale[]).filter((l) => l !== locale).map((l) => (
        <CommandItem key={l} value={action(`${fmt(p.language, { name: LOCALES[l] })} language ${l}`)} onSelect={run(() => setLocale(l))}>
          <Languages /> {fmt(p.language, { name: LOCALES[l] })}
        </CommandItem>
      ))}
      {LAYOUT_MODES.map((mode) => (
        <CommandItem
          key={mode}
          value={action(`${fmt(p.layoutMode, { name: t.settings.modes[mode] })} layout ${mode}`)}
          data-checked={mode === layoutMode}
          onSelect={run(() => useSettings.getState().set({ layoutMode: mode }))}
        >
          <LayoutPanelLeft /> {fmt(p.layoutMode, { name: t.settings.modes[mode] })}
        </CommandItem>
      ))}
      <CommandItem value={action(`${p.refresh} refresh reload`)} onSelect={run(actions.refresh)}>
        <RotateCw /> {p.refresh}
        <Shortcut id="refresh" />
      </CommandItem>
      <CommandItem value={action(`${maximized ? p.restore : p.maximize} maximize restore`)} onSelect={run(actions.toggleMaximize)}>
        {maximized ? <Minimize2 /> : <Maximize2 />} {maximized ? p.restore : p.maximize}
        <Shortcut id="maximize" />
      </CommandItem>
      <CommandItem value={action(`${p.settings} settings preferences`)} onSelect={run(() => useSettingsSheet.getState().setOpen(true))}>
        <Settings2 /> {p.settings}
      </CommandItem>
      <CommandItem value={action(`${t.layout.shortcuts} keyboard shortcuts help`)} onSelect={run(actions.openShortcuts)}>
        <Keyboard /> {t.layout.shortcuts}
        <Shortcut id="help" />
      </CommandItem>
      <CommandItem value={action(`${t.layout.lockScreen} lock`)} onSelect={run(actions.lock)}>
        <Lock /> {t.layout.lockScreen}
        <Shortcut id="lock" />
      </CommandItem>
      <CommandItem value={action(`${t.auth.logout} logout sign out`)} onSelect={run(() => void actions.signOut())}>
        <LogOut /> {t.auth.logout}
      </CommandItem>
    </CommandGroup>
  )
  const pageGroups = groups.map(([group, items]) => {
    const values = items.map((m) => pageValue(m, `page:${m.id}`))
    const element = (
      <CommandGroup key={`page:${group}`} heading={group ? menuTitle(t, group) : p.pages}>
        {items.map((m) => pageItem(m, `page:${m.id}`))}
      </CommandGroup>
    )
    return { element, score: search ? best(values) : 0 }
  })
  const ordered = [{ element: actionsGroup, score: search ? best(actionValues) : 0 }, ...pageGroups]
    // Stable: with equal scores (or no search) actions stay first and pages keep the menu order.
    .sort((a, b) => b.score - a.score)
    .map((g) => g.element)

  return (
    <CommandDialog open={open} onOpenChange={onOpenChange} title={t.layout.searchMenus} description={p.placeholder}>
      <Command>
        <CommandInput placeholder={p.placeholder} value={search} onValueChange={setSearch} />
        <CommandList>
          <CommandEmpty>{t.layout.noResults}</CommandEmpty>
          {/* Recent pages repeat entries of the page list: only before typing. */}
          {!search && recent.length > 0 && (
            <CommandGroup heading={p.recent}>{recent.map((m) => pageItem(m, `recent:${m.path}`))}</CommandGroup>
          )}
          {ordered}
        </CommandList>
      </Command>
    </CommandDialog>
  )
}
