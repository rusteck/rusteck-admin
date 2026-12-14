import { create } from 'zustand'
import { createJSONStorage, persist } from 'zustand/middleware'

export interface PageTab {
  path: string
  /** Menu title as stored on the server (translated at render time). */
  title: string
  /** Query string the page was last shown with, e.g. `?status=1`. */
  search?: string
}

interface TabsState {
  tabs: PageTab[]
  /** Bumped to remount a page ("Refresh" on its tab). */
  refreshKeys: Record<string, number>
  open: (tab: PageTab) => void
  /** Removes tabs; returns the path to show if the active one was closed. */
  close: (paths: string[], active: string) => string | null
  refresh: (path: string) => void
}

export const useTabs = create<TabsState>()(
  persist(
    (set, get) => ({
      tabs: [],
      refreshKeys: {},
      open: (tab) =>
        set((s) => {
          const i = s.tabs.findIndex((t) => t.path === tab.path)
          if (i === -1) return { tabs: [...s.tabs, tab] }
          if (s.tabs[i].title === tab.title && s.tabs[i].search === tab.search) return s
          const tabs = [...s.tabs]
          tabs[i] = tab
          return { tabs }
        }),
      close: (paths, active) => {
        const { tabs } = get()
        const remaining = tabs.filter((t) => !paths.includes(t.path))
        set({ tabs: remaining })
        if (!paths.includes(active)) return null
        // Prefer the tab to the left of the closed active one.
        const index = tabs.findIndex((t) => t.path === active)
        return (remaining[Math.min(index, remaining.length) - 1] ?? remaining[0])?.path ?? '/'
      },
      refresh: (path) => set((s) => ({ refreshKeys: { ...s.refreshKeys, [path]: (s.refreshKeys[path] ?? 0) + 1 } })),
    }),
    {
      name: 'rusteck-tabs',
      storage: createJSONStorage(() => sessionStorage),
      partialize: (s) => ({ tabs: s.tabs }),
    },
  ),
)
