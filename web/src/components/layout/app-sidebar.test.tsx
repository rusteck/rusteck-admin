import { act, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { SidebarProvider } from '@/components/ui/sidebar'
import { useLocale } from '@/i18n'
import type { MenuNode } from '@/lib/types'
import { renderWithApp } from '@/test/render'
import { AppSidebar } from './app-sidebar'

const node = (id: number, title: string, path: string, icon: string | null, children: MenuNode[] = []): MenuNode => ({
  id, parent_id: 0, title, path, component: children.length ? null : path, icon, sort: id, hidden: false, permission: null,
  keep_alive: false, link: null, embed: false, query: null, children,
})

const MENUS = [
  node(1, 'Dashboard', '/dashboard', 'LayoutDashboard'),
  node(2, 'Organization', '/org', 'Building2', [node(3, 'Users', '/system/users', 'Users'), node(4, 'Departments', '/system/departments', null)]),
]

vi.mock('@/lib/queries', async (orig) => ({
  ...(await orig<typeof import('@/lib/queries')>()),
  useMyMenus: () => ({ data: MENUS, isLoading: false }),
}))

function setWidth(width: number) {
  Object.defineProperty(window, 'innerWidth', { configurable: true, value: width })
  window.matchMedia = ((query: string) => ({
    matches: width < 768, media: query, onchange: null,
    addEventListener: () => {}, removeEventListener: () => {}, addListener: () => {}, removeListener: () => {}, dispatchEvent: () => false,
  })) as typeof window.matchMedia
}

beforeEach(() => {
  setWidth(1280)
  useLocale.setState({ locale: 'en' })
})
afterEach(() => { document.cookie = 'sidebar_state=; max-age=0; path=/' })

const renderSidebar = (path: string, defaultOpen: boolean) =>
  renderWithApp(<SidebarProvider defaultOpen={defaultOpen}><AppSidebar /></SidebarProvider>, path)

const sidebar = () => document.querySelector<HTMLElement>('[data-slot=sidebar]')!

describe('AppSidebar collapsed to icons', () => {
  it('keeps one-line labels for screen readers and opens a group\'s pages in a flyout', async () => {
    renderSidebar('/system/users', false)
    expect(sidebar().dataset.collapsible).toBe('icon')

    // Labels stay in the DOM (accessible names), styled not to wrap and to fade out.
    const label = screen.getByText('Dashboard')
    expect(label.className).toContain('whitespace-nowrap')
    expect(label.className).toContain('group-data-[collapsible=icon]:opacity-0')

    // The group is a menu trigger, not an inline collapsible; it stays marked active.
    const group = screen.getByRole('button', { name: 'Organization' })
    expect(group.getAttribute('aria-haspopup')).toBe('menu')
    expect(group.dataset.active).toBeDefined()
    expect(screen.queryByRole('link', { name: 'Users' })).toBeNull()

    await userEvent.click(group)
    const menu = await screen.findByRole('menu')
    const users = within(menu).getByRole('menuitem', { name: 'Users' })
    expect(users.getAttribute('href')).toBe('/system/users')
    expect(users.getAttribute('aria-current')).toBe('page')
    // A page with no icon shows its first letter.
    expect(within(menu).getByRole('menuitem', { name: 'Departments' }).querySelector('svg[data-menu-initial="D"]')).not.toBeNull()
  })

  it('folds groups out in place when expanded', () => {
    renderSidebar('/system/users', true)
    expect(sidebar().dataset.state).toBe('expanded')
    expect(screen.getByRole('button', { name: 'Organization' }).getAttribute('aria-haspopup')).toBeNull()
    expect(screen.getByRole('link', { name: 'Users' }).getAttribute('href')).toBe('/system/users')
  })

  it('restores the collapsed state saved by the last toggle', () => {
    document.cookie = 'sidebar_state=false; path=/'
    renderSidebar('/dashboard', true)
    expect(sidebar().dataset.state).toBe('collapsed')
  })

  it('is a full drawer on phones, whatever the saved state', async () => {
    setWidth(390)
    document.cookie = 'sidebar_state=false; path=/'
    renderSidebar('/system/users', true)
    await act(async () => {})
    expect(document.querySelector('[data-slot=sidebar][data-collapsible]')).toBeNull()
  })
})
