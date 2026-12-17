import { toast } from 'sonner'
import { getT } from '@/i18n'
import { api } from '@/lib/api'
import { errorMessage } from '@/lib/queries'

export interface ExportJob {
  id: number
  status: 'pending' | 'done' | 'failed'
  filename: string | null
  size: number
  error: string | null
  created_at: string
  finished_at: string | null
}

type Query = Record<string, string | number | undefined | null>

/** Exports this page is waiting for itself: their notifications need no toast. */
const awaited = new Set<string>()
/** Exports asked for whose id is not known yet: a quick one can be done before the answer is here. */
let asking = 0
export const isAwaited = (subject: string | null | undefined) =>
  !!subject?.startsWith('export:') && (asking > 0 || awaited.has(subject))

/** How long to wait on the page before leaving it to the notification. */
const PATIENCE = 15_000
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms))

/**
 * Exports `path` (any `…/export` route) in the background. A quick one downloads by itself;
 * for a slow one the user goes on working and gets a notification. Never throws.
 */
export async function exportInBackground(path: string, query?: Query) {
  const t = getT().notifications
  let subject = ''
  try {
    asking++
    const id = await api.post<number>('/exports', { path, query: query ?? {} }).finally(() => asking--)
    subject = `export:${id}`
    awaited.add(subject)
    for (const until = Date.now() + PATIENCE; Date.now() < until; ) {
      await sleep(400)
      const job = await api.get<ExportJob>(`/exports/${id}`)
      if (job.status === 'done') return await api.download(`/exports/${id}/download`)
      if (job.status === 'failed') {
        toast.error(errorMessage(new Error(job.error ?? t.exportFailed)))
        return
      }
    }
    toast.info(t.exportSlow)
  } catch (e) {
    toast.error(errorMessage(e))
  } finally {
    awaited.delete(subject)
  }
}
