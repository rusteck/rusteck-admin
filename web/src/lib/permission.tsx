import { useMe } from '@/lib/queries'

/**
 * Button-level permission check. Hides UI only: the server still checks every API call,
 * so grant the matching API to the role as well.
 */
export function usePermission() {
  const { data: me } = useMe()
  const codes = new Set(me?.permissions ?? [])
  return (code: string) => !!me && (me.is_admin || codes.has(code))
}

/** Renders `children` only when the current user holds `code`. */
export function Can({ code, children, fallback = null }: { code: string; children: React.ReactNode; fallback?: React.ReactNode }) {
  return usePermission()(code) ? children : fallback
}
