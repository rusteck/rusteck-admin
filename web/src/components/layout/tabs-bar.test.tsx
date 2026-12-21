import { act, fireEvent, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { useLocation } from 'react-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { MenuNode } from '@/lib/types'
import { useEscapeRestores, useMaximized } from '@/stores/layout'
import { useTabs } from '@/stores/tabs'
import { fakeApi, renderWithApp } from '@/test/render'
import { TabsBar } from './tabs-bar'

const page = (id: number, title: string, path: string): MenuNode => ({
  id, parent_id: 0, title, path, component: path.slice(1), icon: null, sort: id, hidden: false, permission: null,
  keep_alive: false, link: null, embed: false, query: null, children: [],
})
const MENUS = [page(1, 'Dashboard', '/dashboard'), page(2, 'Users', '/users'), page(3, 'Roles', '/roles'), page(4, 'Menus', '/menus')]

function Where() {
  return <output data-testid="where">{useLocation().pathname}</output>
}

function Bar() {
  useEscapeRestores()
  return <><TabsBar /><Where /></>
}

const tabNames = () => screen.getAllByRole('tab').map((t) => t.textContent)
const tab = (name: string) => screen.getAllByRole('tab').find((t) => t.textContent === name)!
const openMenu = async (name: string) => {
  fireEvent.contextMenu(tab(name))
  return screen.findByRole('menu')
}

beforeEach(() => {
  sessionStorage.clear()
  vi.stubGlobal('fetch', fakeApi({ 'GET /auth/menus': MENUS }).fetch)
  // cmdk measures its list; jsdom has no ResizeObserver.
  vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} })
  Element.prototype.scrollIntoView ??= () => {}
  useTabs.setState({ tabs: MENUS.map((m) => ({ path: m.path, title: m.title })), titles: {}, refreshKeys: {} })
  useMaximized.setState({ maximized: false })
})
afterEach(() => vi.unstubAllGlobals())

describe('TabsBar context menu', () => {
  it('closes the tabs to the left of the clicked one', async () => {
    renderWithApp(<Bar />, '/roles')
    await userEvent.click(within(await openMenu('角色管理')).getByRole('menuitem', { name: '关闭左侧' }))
    expect(tabNames()).toEqual(['角色管理', '菜单管理'])
  })

  it('pins a tab to the front, where it cannot be closed', async () => {
    renderWithApp(<Bar />, '/dashboard')
    await userEvent.click(within(await openMenu('菜单管理')).getByRole('menuitem', { name: '固定' }))
    expect(tabNames()).toEqual(['菜单管理', '仪表盘', '用户管理', '角色管理'])
    // Its close button became an unpin button.
    expect(within(tab('菜单管理')).getByRole('button', { name: '取消固定' })).toBeTruthy()
    // Close all keeps it; closing it from its own menu is not offered.
    await userEvent.click(within(await openMenu('菜单管理')).getByRole('menuitem', { name: '全部关闭' }))
    expect(tabNames()).toEqual(['菜单管理'])
    expect(screen.getByTestId('where').textContent).toBe('/menus')
    const menu = await openMenu('菜单管理')
    expect(within(menu).getByRole('menuitem', { name: '关闭' }).getAttribute('aria-disabled')).toBe('true')
    await userEvent.click(within(menu).getByRole('menuitem', { name: '取消固定' }))
    expect(useTabs.getState().tabs[0].pinned).toBe(false)
  })

  it('opens the page in a new window, with its query', async () => {
    const open = vi.fn()
    vi.stubGlobal('open', open)
    useTabs.setState({ tabs: [{ path: '/users', title: 'Users', search: '?page=2' }] })
    renderWithApp(<Bar />, '/users')
    await userEvent.click(within(await openMenu('用户管理')).getByRole('menuitem', { name: '在新窗口打开' }))
    expect(open).toHaveBeenCalledWith('/users?page=2', '_blank', 'noopener')
  })

  it('shows the title a page set instead of the menu title', async () => {
    useTabs.getState().setTitle('/users', '编辑 张三')
    renderWithApp(<Bar />, '/users')
    expect(tabNames()).toContain('编辑 张三')
  })
})

describe('TabsBar tab list', () => {
  it('lists every open tab, filters by search and switches tab', async () => {
    renderWithApp(<Bar />, '/dashboard')
    await userEvent.click(screen.getByRole('button', { name: '全部标签与操作' }))
    const list = await screen.findByRole('listbox')
    expect(within(list).getAllByRole('option').map((o) => o.textContent?.trim())).toEqual(
      expect.arrayContaining(['仪表盘', '用户管理', '角色管理', '菜单管理', '关闭其他', '关闭左侧']),
    )
    await userEvent.type(screen.getByPlaceholderText('搜索已打开的标签…'), 'roles')
    await waitFor(() => expect(within(list).getAllByRole('option').map((o) => o.textContent?.trim())).toEqual(['角色管理']))
    await userEvent.click(within(list).getByRole('option', { name: '角色管理' }))
    expect(screen.getByTestId('where').textContent).toBe('/roles')
  })
})

describe('TabsBar maximize', () => {
  it('toggles from the button and leaves with Escape', async () => {
    renderWithApp(<Bar />, '/users')
    await userEvent.click(screen.getByRole('button', { name: '内容区最大化' }))
    expect(useMaximized.getState().maximized).toBe(true)
    expect(screen.getByRole('button', { name: '恢复布局' }).getAttribute('aria-pressed')).toBe('true')
    act(() => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    })
    expect(useMaximized.getState().maximized).toBe(false)
  })

  it('maximizes from a tab menu, switching to that tab', async () => {
    renderWithApp(<Bar />, '/users')
    await userEvent.click(within(await openMenu('角色管理')).getByRole('menuitem', { name: '内容区最大化' }))
    expect(useMaximized.getState().maximized).toBe(true)
    expect(screen.getByTestId('where').textContent).toBe('/roles')
  })
})
