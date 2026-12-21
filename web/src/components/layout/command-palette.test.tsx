import { screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { Route, Routes, useLocation } from 'react-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useLocale } from '@/i18n'
import type { MenuNode } from '@/lib/types'
import { useLock } from '@/stores/lock'
import { useRecent } from '@/stores/recent'
import { useSettings } from '@/stores/settings'
import { fakeApi, renderWithApp } from '@/test/render'
import CommandPalette from './command-palette'

const menu = (id: number, title: string, path: string): MenuNode => ({
  id, parent_id: 0, title, path, component: path.slice(1), icon: null, sort: id, hidden: false, permission: null,
  keep_alive: false, link: null, embed: false, query: null, children: [],
})
const MENUS = [menu(1, 'Users', '/users'), menu(2, 'Roles', '/roles'), menu(3, 'Files', '/files')]

function Where() {
  return <p data-testid="where">{useLocation().pathname}</p>
}

function renderPalette(onOpenChange = vi.fn()) {
  renderWithApp(
    <Routes>
      <Route path="*" element={<><CommandPalette open onOpenChange={onOpenChange} /><Where /></>} />
    </Routes>,
    '/users',
  )
  return onOpenChange
}

beforeEach(() => {
  vi.stubGlobal('fetch', fakeApi({ 'GET /auth/menus': MENUS }).fetch)
  // Runs the palette's deferred action at once.
  vi.stubGlobal('requestAnimationFrame', (fn: FrameRequestCallback) => (fn(0), 0))
  // cmdk measures its list; jsdom has no ResizeObserver.
  vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} })
  Element.prototype.scrollIntoView ??= () => {}
  useRecent.setState({ paths: ['/users', '/files', '/roles'] })
})

afterEach(() => {
  vi.unstubAllGlobals()
  useLock.setState({ locked: false, failures: 0 })
  useSettings.getState().reset()
  useLocale.getState().setLocale('zh-CN')
})

describe('CommandPalette', () => {
  it('lists recent pages, except the current one, before typing', async () => {
    renderPalette()
    const recent = await screen.findByRole('group', { name: '最近访问' })
    expect(recent.textContent).toContain('/files')
    expect(recent.textContent).not.toContain('/users')
    await userEvent.type(screen.getByRole('combobox'), 'files')
    await waitFor(() => expect(screen.queryByRole('group', { name: '最近访问' })).toBeNull())
  })

  it('navigates to a recent page', async () => {
    const onOpenChange = renderPalette()
    const recent = await screen.findByRole('group', { name: '最近访问' })
    await userEvent.click(recent.querySelector('[cmdk-item]')!)
    expect(onOpenChange).toHaveBeenCalledWith(false)
    expect(screen.getByTestId('where').textContent).toBe('/files')
  })

  it('locks the screen and switches the layout', async () => {
    renderPalette()
    await userEvent.click(await screen.findByRole('option', { name: /锁屏/ }))
    expect(useLock.getState().locked).toBe(true)
    await userEvent.click(screen.getByRole('option', { name: /布局：顶部菜单/ }))
    expect(useSettings.getState().layoutMode).toBe('horizontal')
  })

  it('puts the best match first, so Enter opens the page typed rather than a fuzzy action', async () => {
    // In English "Users" also fuzzy-matches the action "Keyboard shortcuts keyboard shortcuts help".
    useLocale.getState().setLocale('en')
    const onOpenChange = renderPalette()
    await screen.findByRole('option', { name: /Keyboard shortcuts/ })
    await userEvent.type(screen.getByRole('combobox'), 'Users')
    await waitFor(() => expect(screen.getAllByRole('option')[0].textContent).toContain('/users'))
    await userEvent.keyboard('{Enter}')
    expect(onOpenChange).toHaveBeenCalledWith(false)
    expect(screen.getByTestId('where').textContent).toBe('/users')
  })

  it('shows this platform\'s keys next to actions', async () => {
    renderPalette()
    const lock = await screen.findByRole('option', { name: /锁屏/ })
    expect(lock.textContent).toMatch(/(⌥|Alt )L/)
  })
})
