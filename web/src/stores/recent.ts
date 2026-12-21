import { create } from 'zustand'
import { persist } from 'zustand/middleware'

/** Pages kept in "Recently visited" of the command palette. */
export const RECENT_LIMIT = 6

/** `paths` with `path` moved (or added) to the front, at most `limit` long. */
export function pushRecent(paths: string[], path: string, limit = RECENT_LIMIT): string[] {
  return [path, ...paths.filter((p) => p !== path)].slice(0, limit)
}

interface RecentState {
  /** Most recent first. */
  paths: string[]
  /** User the list belongs to; another user signing in on this browser starts empty. */
  owner?: number
  visit: (path: string) => void
  claim: (id: number) => void
}

export const useRecent = create<RecentState>()(
  persist(
    (set) => ({
      paths: [],
      visit: (path) => set((s) => (s.paths[0] === path ? s : { paths: pushRecent(s.paths, path) })),
      claim: (id) => set((s) => (s.owner === id ? s : { owner: id, paths: s.owner === undefined ? s.paths : [] })),
    }),
    { name: 'rusteck-recent', partialize: (s) => ({ paths: s.paths, owner: s.owner }) },
  ),
)
