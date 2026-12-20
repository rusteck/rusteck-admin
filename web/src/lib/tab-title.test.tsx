import { renderHook } from '@testing-library/react'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { MemoryRouter } from 'react-router'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useTabs } from '@/stores/tabs'
import { documentTitle, useDocumentTitle } from './site'
import { PagePathContext, useTabTitle } from './tab-title'

const wrapper = (path: string, page?: string) =>
  function Wrapper({ children }: { children: React.ReactNode }) {
    return (
      <QueryClientProvider client={new QueryClient()}>
        <MemoryRouter initialEntries={[path]}>
          {page ? <PagePathContext value={page}>{children}</PagePathContext> : children}
        </MemoryRouter>
      </QueryClientProvider>
    )
  }

beforeEach(() => {
  vi.stubGlobal('fetch', async () => new Response(JSON.stringify({ code: 0, data: { 'site.name': 'Acme' } })))
  useTabs.setState({ titles: {} })
})

describe('useTabTitle', () => {
  it('names the current page’s tab, and goes back to the menu title when cleared', () => {
    const { rerender } = renderHook(({ title }) => useTabTitle(title), { wrapper: wrapper('/users'), initialProps: { title: '编辑 张三' as string | null } })
    expect(useTabs.getState().titles).toEqual({ '/users': '编辑 张三' })
    rerender({ title: null })
    expect(useTabs.getState().titles).toEqual({})
  })

  it('names a kept-alive page by its own path, not the URL', () => {
    renderHook(() => useTabTitle('Report 7'), { wrapper: wrapper('/users', '/reports') })
    expect(useTabs.getState().titles).toEqual({ '/reports': 'Report 7' })
  })
})

describe('document title', () => {
  it('reads page - site, or the site alone', () => {
    expect(documentTitle('用户管理', 'rusteck')).toBe('用户管理 - rusteck')
    expect(documentTitle(undefined, 'rusteck')).toBe('rusteck admin')
  })

  it('follows the page and the site name from the server', async () => {
    const { rerender } = renderHook(({ page }) => useDocumentTitle(page), { wrapper: wrapper('/'), initialProps: { page: '用户管理' } })
    expect(document.title).toBe('用户管理 - rusteck')
    await vi.waitFor(() => expect(document.title).toBe('用户管理 - Acme'))
    rerender({ page: '编辑 张三' })
    expect(document.title).toBe('编辑 张三 - Acme')
  })
})
