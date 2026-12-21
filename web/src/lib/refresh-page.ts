import type { Query, QueryClient } from '@tanstack/react-query'
import { flushSync } from 'react-dom'
import { useTabs } from '@/stores/tabs'

/**
 * "Refresh" on a tab: remounts that page and refetches the queries it reads, nothing else.
 *
 * The page's queries are the ones whose observers go away as it unmounts. Each is marked stale
 * right then, so the remounted page refetches it while still showing the cached data (no
 * skeleton). Other pages, kept-alive ones included, and the header keep their data and do not
 * refetch, unlike a global `invalidateQueries()`.
 */
export function refreshPage(client: QueryClient, path: string): Query[] {
  const used = new Set<Query>()
  const stop = client.getQueryCache().subscribe((event) => {
    if (event.type === 'observerRemoved') {
      used.add(event.query)
      event.query.invalidate()
    }
  })
  try {
    // Synchronous, so the old page's effects are cleaned up (observers removed) before the new
    // one subscribes, all inside this call.
    flushSync(() => useTabs.getState().refresh(path))
  } finally {
    stop()
  }
  return [...used]
}
