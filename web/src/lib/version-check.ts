import { useEffect } from 'react'
import { toast } from 'sonner'
import { getT } from '@/i18n'

/** How often to look for a new deployment, and the least time between two looks. */
const EVERY = 5 * 60_000
const AT_MOST_EVERY = 60_000

/**
 * The entry script of an index.html (`/assets/index-<hash>.js` after a build). Its hash changes
 * with every build whose code changed, so a different one means a new deployment.
 */
export function entryScript(html: string): string | null {
  const doc = new DOMParser().parseFromString(html, 'text/html')
  return doc.querySelector('script[type="module"][src]')?.getAttribute('src') ?? null
}

/** Whether the served index.html loads another entry script than this page did. */
export async function newVersionDeployed(current: string, fetcher: typeof fetch = fetch): Promise<boolean> {
  const res = await fetcher('/', { cache: 'no-store', headers: { Accept: 'text/html' } })
  if (!res.ok) return false
  const served = entryScript(await res.text())
  return !!served && served !== current
}

/**
 * Offers a reload once a new build is deployed: checks every few minutes and when the browser tab
 * comes back into view. Production builds only (the dev server has no hashed entry).
 */
export function useVersionCheck(enabled = import.meta.env.PROD) {
  useEffect(() => {
    const current = document.querySelector('script[type="module"][src]')?.getAttribute('src')
    if (!enabled || !current) return
    let last = Date.now()
    let found = false
    const check = async () => {
      if (found || Date.now() - last < AT_MOST_EVERY) return
      last = Date.now()
      // Offline, or the server is restarting for the deployment: try again next time.
      if (!(await newVersionDeployed(current).catch(() => false))) return
      found = true
      const t = getT().layout
      toast.info(t.newVersion, {
        id: 'new-version',
        description: t.newVersionHint,
        duration: Infinity,
        action: { label: t.reload, onClick: () => window.location.reload() },
      })
    }
    const timer = window.setInterval(check, EVERY)
    const onVisible = () => document.visibilityState === 'visible' && void check()
    document.addEventListener('visibilitychange', onVisible)
    return () => {
      window.clearInterval(timer)
      document.removeEventListener('visibilitychange', onVisible)
    }
  }, [enabled])
}
