import { getT } from '@/i18n'
import { useQuery } from '@tanstack/react-query'
import { api } from '@/lib/api'
import type { Me, MenuNode } from '@/lib/types'

export const useMe = () => useQuery({ queryKey: ['me'], queryFn: () => api.get<Me>('/auth/me') })

export const useMyMenus = () => useQuery({ queryKey: ['my-menus'], queryFn: () => api.get<MenuNode[]>('/auth/menus') })

/** A menu that opens inside the app: a page component or an embedded link. */
export const isPage = (m: MenuNode) => !!m.component || (!!m.link && m.embed)

/** A menu that opens in a new browser tab. */
export const isExternal = (m: MenuNode) => !!m.link && !m.embed

/** Where a menu entry navigates inside the app: its path plus its query. */
export const menuHref = (m: MenuNode) => (m.query ? `${m.path}?${m.query}` : m.path)

export function flattenMenus(nodes: MenuNode[]): MenuNode[] {
  return nodes.flatMap((n) => [n, ...flattenMenus(n.children)])
}

export function formatTime(iso: string) {
  return new Date(iso).toLocaleString()
}

export function errorMessage(e: unknown) {
  const msg = e instanceof Error ? e.message : String(e)
  return getT().serverErrors[msg] ?? msg
}
