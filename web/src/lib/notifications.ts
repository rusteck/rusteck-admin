import { type QueryClient, useQuery, useQueryClient } from '@tanstack/react-query'
import { useEffect } from 'react'
import { useNavigate } from 'react-router'
import { toast } from 'sonner'
import { getT } from '@/i18n'
import { api } from '@/lib/api'
import { isAwaited } from '@/lib/exports'
import { errorMessage } from '@/lib/queries'
import { sseParser } from '@/lib/sse'
import { useAuth } from '@/stores/auth'

export type Level = 'info' | 'success' | 'warning' | 'error'

export interface Notification {
  id: number
  level: Level
  title: string
  body: string | null
  link: string | null
  subject: string | null
  sender: string | null
  read: boolean
  created_at: string
}

interface Unread {
  unread: number
  latest: Notification | null
}

const UNREAD = ['notifications-unread']

/** Unread count, kept current by {@link useNotificationStream}. */
export const useUnread = () => useQuery<Unread>({ queryKey: UNREAD, queryFn: () => ({ unread: 0, latest: null }), enabled: false }).data?.unread ?? 0

/** The server writes its own messages in English; people's are shown as written. */
export const notificationTitle = (n: Notification) =>
  n.sender ? n.title : ((getT().systemMessages as Record<string, string>)[n.title] ?? n.title)

export const exportId = (n: Notification) => /^export:(\d+)$/.exec(n.subject ?? '')?.[1]

/** What clicking a notification does, if anything: download its export or open its page. */
export function notificationAction(n: Notification, navigate: (to: string) => void) {
  const id = exportId(n)
  if (id && n.level === 'success') return () => void api.download(`/exports/${id}/download`).catch((e) => toast.error(errorMessage(e)))
  const { link } = n
  return link ? () => navigate(link) : undefined
}

async function read(token: string, signal: AbortSignal, onUnread: (u: Unread) => void) {
  const res = await fetch('/api/notifications/stream', { headers: { Authorization: `Bearer ${token}` }, signal })
  if (res.status === 401) useAuth.getState().logout()
  if (!res.ok || !res.body) throw new Error(res.statusText)
  const feed = sseParser((e) => e.event === 'unread' && onUnread(JSON.parse(e.data) as Unread))
  const reader = res.body.pipeThrough(new TextDecoderStream()).getReader()
  for (;;) {
    const { done, value } = await reader.read()
    if (done) return
    feed(value)
  }
}

function received(client: QueryClient, u: Unread, last: number | null, navigate: (to: string) => void) {
  client.setQueryData(UNREAD, u)
  client.invalidateQueries({ queryKey: ['notifications'] })
  const n = u.latest
  // Nothing pops up for what was already waiting when the page opened.
  if (!n || last === null || n.id <= last || isAwaited(n.subject)) return
  const run = notificationAction(n, navigate)
  const t = getT().notifications
  toast[n.level](notificationTitle(n), {
    description: n.body,
    action: run && { label: exportId(n) ? t.download : t.view, onClick: run },
  })
}

/**
 * Keeps the unread count current and shows new notifications as they arrive. The stream is open
 * only while the page is visible: browsers allow few connections per site, shared by all tabs.
 */
export function useNotificationStream() {
  const client = useQueryClient()
  const navigate = useNavigate()
  const token = useAuth((s) => s.token)
  useEffect(() => {
    if (!token) return
    let last: number | null = null
    let open: AbortController | null = null
    const run = async (control: AbortController) => {
      let wait = 2000
      while (!control.signal.aborted) {
        try {
          await read(token, control.signal, (u) => {
            wait = 2000
            received(client, u, last, navigate)
            last = Math.max(last ?? 0, u.latest?.id ?? 0)
          })
        } catch {
          if (control.signal.aborted) return
          wait = Math.min(wait * 2, 60_000)
        }
        await new Promise((r) => setTimeout(r, wait))
      }
    }
    const sync = () => {
      if (document.hidden) {
        open?.abort()
        open = null
      } else if (!open) {
        open = new AbortController()
        void run(open)
      }
    }
    sync()
    document.addEventListener('visibilitychange', sync)
    return () => {
      document.removeEventListener('visibilitychange', sync)
      open?.abort()
    }
  }, [client, navigate, token])
}
