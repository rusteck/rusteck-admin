import { create } from 'zustand'
import { createJSONStorage, persist, type StateStorage } from 'zustand/middleware'
import { useSettings } from '@/stores/settings'

export interface PageTab {
  path: string
  /** Menu title as stored on the server (translated at render time). */
  title: string
  /** Query string the page was last shown with, e.g. `?status=1`. */
  search?: string
  /** Pinned tabs stay at the front and cannot be closed until unpinned. */
  pinned?: boolean
}

/** Number of pinned tabs; they always come first. */
const pinnedCount = (tabs: PageTab[]) => tabs.filter((t) => t.pinned).length

/** `tabs` with pinned ones first, each group keeping its order. */
export function pinnedFirst(tabs: PageTab[]): PageTab[] {
  const n = pinnedCount(tabs)
  return tabs.slice(0, n).every((t) => t.pinned) ? tabs : [...tabs.filter((t) => t.pinned), ...tabs.filter((t) => !t.pinned)]
}

/**
 * `tabs` with the tab at path `from` moved to where the tab at path `to` is (the tabs between
 * shift over, as in a drag). A tab stays within its group: pinned ones among the pinned at the
 * front, the rest after them. Unknown paths or no change return `tabs` itself.
 */
export function moveTab(tabs: PageTab[], from: string, to: string): PageTab[] {
  const i = tabs.findIndex((t) => t.path === from)
  let j = tabs.findIndex((t) => t.path === to)
  if (i === -1 || j === -1) return tabs
  const pinned = pinnedCount(tabs)
  j = tabs[i].pinned ? Math.min(j, pinned - 1) : Math.max(j, pinned)
  if (i === j) return tabs
  const next = [...tabs]
  next.splice(j, 0, ...next.splice(i, 1))
  return next
}

/** `tabs` with `path` pinned (moved to the end of the pinned tabs) or unpinned (to the start of the rest). */
export function pinTab(tabs: PageTab[], path: string, pinned: boolean): PageTab[] {
  const tab = tabs.find((t) => t.path === path)
  if (!tab || !!tab.pinned === pinned) return tabs
  const rest = tabs.filter((t) => t !== tab)
  const at = pinnedCount(rest)
  return [...rest.slice(0, at), { ...tab, pinned }, ...rest.slice(at)]
}

/**
 * `tabs` cut down to at most `max` (0: no limit) by closing the leftmost unpinned tabs other than
 * `keep` (the one just opened). Pinned tabs never close, so they can leave more than `max` open.
 */
export function capTabs(tabs: PageTab[], max: number, keep: string): PageTab[] {
  if (!max || tabs.length <= max) return tabs
  let extra = tabs.length - max
  return tabs.filter((t) => {
    if (extra <= 0 || t.pinned || t.path === keep) return true
    extra--
    return false
  })
}

interface TabsState {
  tabs: PageTab[]
  /** Id of the user the tabs belong to: another user signing in on this browser starts empty. */
  owner?: number
  /** Bumped to remount a page ("Refresh" on its tab). */
  refreshKeys: Record<string, number>
  /** Titles pages set themselves (useTabTitle) by path, shown instead of the menu title. */
  titles: Record<string, string>
  open: (tab: PageTab) => void
  /**
   * Removes tabs, skipping pinned ones unless `force` (a page that no longer exists); returns the
   * path to show if the active one was closed.
   */
  close: (paths: string[], active: string, force?: boolean) => string | null
  refresh: (path: string) => void
  /** Drag-sorting: moves the tab at `from` to the place of the tab at `to`. */
  move: (from: string, to: string) => void
  pin: (path: string, pinned: boolean) => void
  /** Title shown for a tab instead of its menu title; `undefined` goes back to the menu title. */
  setTitle: (path: string, title: string | undefined) => void
  /** Starts the tab bar of user `id`, emptying it if it was someone else's. */
  claim: (id: number) => void
}

const KEY = 'rusteck-tabs'

/**
 * sessionStorage (this browser tab only) or, with the persistTabs setting, localStorage (every
 * tab and window, and after the browser restarts). Read on every access, so a change of the
 * setting applies to the next save (see moveTabsStorage). The settings store loads synchronously
 * from localStorage first, so the first read already goes to the right storage.
 */
const tabsStorage: StateStorage = {
  getItem: (name) => (useSettings.getState().persistTabs ? localStorage : sessionStorage).getItem(name),
  setItem: (name, value) => (useSettings.getState().persistTabs ? localStorage : sessionStorage).setItem(name, value),
  removeItem: (name) => {
    sessionStorage.removeItem(name)
    localStorage.removeItem(name)
  },
}

export const useTabs = create<TabsState>()(
  persist(
    (set, get) => ({
      tabs: [],
      refreshKeys: {},
      titles: {},
      open: (tab) =>
        set((s) => {
          const i = s.tabs.findIndex((t) => t.path === tab.path)
          if (i === -1) {
            const tabs = capTabs([...s.tabs, tab], useSettings.getState().maxTabs, tab.path)
            const open = new Set(tabs.map((t) => t.path))
            const titles = Object.fromEntries(Object.entries(s.titles).filter(([p]) => open.has(p)))
            return { tabs, titles }
          }
          if (s.tabs[i].title === tab.title && s.tabs[i].search === tab.search) return s
          const tabs = [...s.tabs]
          // Keep what the tab carries beyond the menu (pinned).
          tabs[i] = { ...s.tabs[i], ...tab }
          return { tabs }
        }),
      close: (paths, active, force = false) => {
        const { tabs } = get()
        const closing = new Set(paths.filter((p) => force || !tabs.find((t) => t.path === p)?.pinned))
        if (!closing.size) return null
        const remaining = tabs.filter((t) => !closing.has(t.path))
        const titles = Object.fromEntries(Object.entries(get().titles).filter(([p]) => !closing.has(p)))
        set({ tabs: remaining, titles })
        if (!closing.has(active)) return null
        // Prefer the tab to the left of the closed active one.
        const index = tabs.findIndex((t) => t.path === active)
        const left = tabs.slice(0, Math.max(index, 0)).reverse().find((t) => !closing.has(t.path))
        return (left ?? remaining[0])?.path ?? '/'
      },
      move: (from, to) =>
        set((s) => {
          const tabs = moveTab(s.tabs, from, to)
          return tabs === s.tabs ? s : { tabs }
        }),
      pin: (path, pinned) =>
        set((s) => {
          const tabs = pinTab(s.tabs, path, pinned)
          return tabs === s.tabs ? s : { tabs }
        }),
      setTitle: (path, title) =>
        set((s) => {
          if (s.titles[path] === title) return s
          const titles = { ...s.titles }
          if (title) titles[path] = title
          else delete titles[path]
          return { titles }
        }),
      claim: (id) =>
        set((s) => (s.owner === id ? s : { owner: id, ...(s.owner === undefined ? {} : { tabs: [], titles: {} }) })),
      refresh: (path) => set((s) => ({ refreshKeys: { ...s.refreshKeys, [path]: (s.refreshKeys[path] ?? 0) + 1 } })),
    }),
    {
      name: KEY,
      storage: createJSONStorage(() => tabsStorage),
      partialize: (s) => ({ tabs: s.tabs, titles: s.titles, owner: s.owner }),
      // Saved before pinning existed, or edited by hand: pinned tabs still come first.
      merge: (saved, current) => {
        const { tabs, titles, owner } = (saved ?? {}) as Partial<Pick<TabsState, 'tabs' | 'titles' | 'owner'>>
        return {
          ...current,
          tabs: Array.isArray(tabs) ? pinnedFirst(tabs) : current.tabs,
          titles: titles ?? current.titles,
          owner: typeof owner === 'number' ? owner : current.owner,
        }
      },
    },
  ),
)

/** Empty tab bar, e.g. after signing out or switching roles. */
export const clearTabs = () => useTabs.setState({ tabs: [], titles: {} })

/** After the persistTabs setting changed: the tabs move to the storage it now names. */
export function moveTabsStorage() {
  const other = useSettings.getState().persistTabs ? sessionStorage : localStorage
  other.removeItem(KEY)
  // Any change saves the whole state, to the storage the setting now names.
  useTabs.setState({})
}
