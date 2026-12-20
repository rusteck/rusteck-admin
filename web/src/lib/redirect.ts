/** Query parameter on /login holding the page to return to after signing in. */
export const REDIRECT_PARAM = 'redirect'

/** Pages that make no sense to come back to after signing in. */
const PUBLIC = ['/login', '/setup', '/forgot']

/**
 * `value` if it is a path inside this app, else `null`. Only same-origin paths pass, so a crafted
 * `/login?redirect=https://evil.example` (or `//evil.example`, `/\evil.example`) cannot send a
 * user elsewhere after they sign in.
 */
export function safeRedirect(value: string | null | undefined, origin = window.location.origin): string | null {
  if (!value || !value.startsWith('/') || value.startsWith('//') || value.includes('\\')) return null
  let url: URL
  try {
    url = new URL(value, origin)
  } catch {
    return null
  }
  if (url.origin !== origin) return null
  if (PUBLIC.some((p) => url.pathname === p || url.pathname.startsWith(`${p}/`))) return null
  return url.pathname + url.search + url.hash
}

/** `/login`, remembering `path` (when worth returning to) to come back after signing in. */
export function loginPath(path: string): string {
  const back = safeRedirect(path)
  return back && back !== '/' ? `/login?${REDIRECT_PARAM}=${encodeURIComponent(back)}` : '/login'
}
