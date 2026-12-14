import { useQuery } from '@tanstack/react-query'
import { api } from '@/lib/api'
import type { Me, MenuNode } from '@/lib/types'

export const useMe = () => useQuery({ queryKey: ['me'], queryFn: () => api.get<Me>('/auth/me') })

export const useMyMenus = () => useQuery({ queryKey: ['my-menus'], queryFn: () => api.get<MenuNode[]>('/auth/menus') })

export function flattenMenus(nodes: MenuNode[]): MenuNode[] {
  return nodes.flatMap((n) => [n, ...flattenMenus(n.children)])
}

export function formatTime(iso: string) {
  return new Date(iso).toLocaleString()
}

export function errorMessage(e: unknown) {
  return e instanceof Error ? e.message : String(e)
}
