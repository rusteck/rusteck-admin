import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render } from '@testing-library/react'
import { MemoryRouter } from 'react-router'

/** Renders with a fresh query client and a router at `path`. */
export function renderWithApp(ui: React.ReactElement, path = '/') {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false }, mutations: { retry: false } } })
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={[path]}>{ui}</MemoryRouter>
    </QueryClientProvider>,
  )
}

/** A `fetch` stand-in answering by `METHOD path` with the API's envelope. */
export function fakeApi(routes: Record<string, unknown | ((body: unknown) => unknown)>) {
  const calls: { method: string; url: string; body: unknown }[] = []
  const fetch = async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input)
    const method = init?.method ?? 'GET'
    const body = typeof init?.body === 'string' ? JSON.parse(init.body) : init?.body
    calls.push({ method, url, body })
    const key = `${method} ${url.replace(/^\/api/, '').split('?')[0]}`
    if (!(key in routes)) return new Response(JSON.stringify({ code: 404, msg: `no route ${key}` }), { status: 404 })
    const found = routes[key]
    const data = typeof found === 'function' ? found(body) : found
    return new Response(JSON.stringify({ code: 0, msg: 'ok', data }), { status: 200 })
  }
  return { fetch, calls }
}
