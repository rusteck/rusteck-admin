/** Cookie the sidebar toggle saves its open state in. */
export const SIDEBAR_COOKIE_NAME = 'sidebar_state'

/** The open state saved by the last toggle, or `fallback` when none was saved. */
export function savedSidebarOpen(fallback = true, cookie = typeof document === 'undefined' ? '' : document.cookie) {
  const saved = cookie.split(/;\s*/).find((c) => c.startsWith(`${SIDEBAR_COOKIE_NAME}=`))?.slice(SIDEBAR_COOKIE_NAME.length + 1)
  return saved === 'true' ? true : saved === 'false' ? false : fallback
}
