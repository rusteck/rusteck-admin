import { getT } from '@/i18n'
import { useQuery } from '@tanstack/react-query'
import { ApiError, api } from '@/lib/api'
import type { Me, MenuNode } from '@/lib/types'
import { useAuth } from '@/stores/auth'

export const useMe = () => useQuery({ queryKey: ['me'], queryFn: () => api.get<Me>('/auth/me') })

const MENUS_CACHE = 'rusteck-menus'

/** Last menus fetched with this token: shown at once on reload while fresh ones load. */
function cachedMenus(): MenuNode[] | undefined {
  try {
    const hit = JSON.parse(sessionStorage.getItem(MENUS_CACHE) ?? 'null') as { token: string; menus: MenuNode[] } | null
    return hit && hit.token === useAuth.getState().token ? hit.menus : undefined
  } catch {
    return undefined
  }
}

export const useMyMenus = () =>
  useQuery({
    queryKey: ['my-menus'],
    queryFn: async () => {
      const menus = await api.get<MenuNode[]>('/auth/menus')
      sessionStorage.setItem(MENUS_CACHE, JSON.stringify({ token: useAuth.getState().token, menus }))
      return menus
    },
    placeholderData: cachedMenus,
  })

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
  if (e instanceof ApiError && e.fields?.length) {
    const t = getT()
    return e.fields
      .map((f) => {
        const text = t.serverErrors[f.message] ?? f.message
        return `${f.field}: ${text}`
      })
      .join('\n')
  }
  const msg = e instanceof Error ? e.message : String(e)
  return getT().serverErrors[msg] ?? msg
}
