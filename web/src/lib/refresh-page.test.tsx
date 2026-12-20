import { QueryClient, QueryClientProvider, useQueries } from '@tanstack/react-query'
import { act, render, screen, waitFor } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import { useTabs } from '@/stores/tabs'
import { refreshPage } from './refresh-page'

const calls: Record<string, number> = {}
const fetcher = (key: string) => async () => {
  calls[key] = (calls[key] ?? 0) + 1
  return `${key}#${calls[key]}`
}

function Reads({ keys }: { keys: string[] }) {
  const results = useQueries({ queries: keys.map((k) => ({ queryKey: [k], queryFn: fetcher(k) })) })
  return <p>{results.map((r) => r.data ?? '…').join(' ')}</p>
}

/** Like AppLayout: each page remounts when its refresh key changes. */
function Layout() {
  const keys = useTabs((s) => s.refreshKeys)
  return (
    <>
      <header><Reads keys={['me']} /></header>
      <div key={`users#${keys['/users'] ?? 0}`} data-testid="users"><Reads keys={['users', 'me']} /></div>
      {/* A kept-alive page, hidden. */}
      <div key={`roles#${keys['/roles'] ?? 0}`} hidden data-testid="roles"><Reads keys={['roles']} /></div>
    </>
  )
}

describe('refreshPage', () => {
  beforeEach(() => {
    for (const k of Object.keys(calls)) delete calls[k]
    useTabs.setState({ refreshKeys: {} })
  })

  it('refetches only the queries the refreshed page reads', async () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    render(<QueryClientProvider client={client}><Layout /></QueryClientProvider>)
    await waitFor(() => expect(screen.getByTestId('users').textContent).toBe('users#1 me#1'))
    await waitFor(() => expect(calls).toEqual({ me: 1, users: 1, roles: 1 }))

    let used: unknown[] = []
    act(() => {
      used = refreshPage(client, '/users')
    })
    expect(used).toHaveLength(2)
    // The page keeps showing what it had while it refetches: no skeleton.
    expect(screen.getByTestId('users').textContent).toBe('users#1 me#1')
    await waitFor(() => expect(screen.getByTestId('users').textContent).toBe('users#2 me#2'))
    // The kept-alive page was not touched.
    expect(calls).toEqual({ me: 2, users: 2, roles: 1 })
    expect(client.getQueryState(['roles'])?.isInvalidated).toBe(false)
  })

  it('reports nothing for a page that is not on screen', () => {
    const client = new QueryClient()
    render(<QueryClientProvider client={client}><Layout /></QueryClientProvider>)
    let used: unknown[] = ['x']
    act(() => {
      used = refreshPage(client, '/elsewhere')
    })
    expect(used).toEqual([])
  })
})
