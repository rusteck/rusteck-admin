import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { RotateCcw, Trash2 } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { ConfirmButton, PageHeader } from '@/components/common'
import { type Column, DataTable, usePaging } from '@/components/data-table'
import { FilterSelect } from '@/components/filter-select'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/components/ui/sheet'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { usePermission } from '@/lib/permission'
import { errorMessage, formatTime } from '@/lib/queries'
import type { Page } from '@/lib/types'

type Status = 'pending' | 'running' | 'done' | 'failed'
const STATUSES: Status[] = ['pending', 'running', 'done', 'failed']

interface QueueJob {
  id: number
  task: string
  payload: string | null
  status: Status
  attempts: number
  max_attempts: number
  priority: number
  run_at: string
  message: string | null
  user_id: number | null
  created_at: string
  started_at: string | null
  finished_at: string | null
}

type Overview = Record<Status, number> & { tasks: { key: string; description: string; max_attempts: number }[] }

const COLOR: Record<Status, string> = {
  pending: 'text-amber-600 dark:text-amber-400',
  running: 'text-sky-600 dark:text-sky-400',
  done: 'text-emerald-600 dark:text-emerald-400',
  failed: 'text-destructive',
}

const pretty = (json: string) => {
  try {
    return JSON.stringify(JSON.parse(json), null, 2)
  } catch {
    return json
  }
}

function Detail({ job, onClose }: { job: QueueJob; onClose: () => void }) {
  const t = useT()
  const s = t.queue
  const rows: [string, React.ReactNode][] = [
    [s.status, <span key="s" className={COLOR[job.status]}>{s.statuses[job.status]}</span>],
    [s.attempts, `${job.attempts} / ${job.max_attempts}`],
    [s.priority, job.priority],
    [t.common.created, formatTime(job.created_at)],
    [s.runAt, formatTime(job.run_at)],
    [s.startedAt, job.started_at ? formatTime(job.started_at) : '–'],
    [s.finishedAt, job.finished_at ? formatTime(job.finished_at) : '–'],
    [s.userId, job.user_id ?? '–'],
  ]
  return (
    <Sheet open onOpenChange={(open) => !open && onClose()}>
      <SheetContent className="overflow-y-auto sm:max-w-xl">
        <SheetHeader>
          <SheetTitle>{fmt(s.detailTitle, { id: job.id })}</SheetTitle>
          <SheetDescription className="font-mono">{job.task}</SheetDescription>
        </SheetHeader>
        <dl className="grid grid-cols-[6rem_1fr] gap-x-4 gap-y-3 px-4 text-sm">
          {rows.map(([k, v]) => (
            <div key={k} className="contents">
              <dt className="text-muted-foreground">{k}</dt>
              <dd>{v}</dd>
            </div>
          ))}
        </dl>
        <div className="grid gap-4 px-4 pb-6 text-sm">
          {([[s.message, job.message ?? '–'], [s.payload, job.payload === null ? s.secret : pretty(job.payload)]] as const).map(([label, text]) => (
            <div key={label} className="grid gap-1.5">
              <span className="font-medium">{label}</span>
              <pre className="max-h-80 overflow-auto rounded-md bg-muted p-3 font-mono text-xs break-all whitespace-pre-wrap">{text}</pre>
            </div>
          ))}
        </div>
      </SheetContent>
    </Sheet>
  )
}

export default function QueuePage() {
  const t = useT()
  const s = t.queue
  const can = usePermission()
  const queryClient = useQueryClient()
  const paging = usePaging(20)
  const [filters, setFilters] = useState({ status: '', task: '' })
  const [selected, setSelected] = useState<Set<number | string>>(new Set())
  const [detail, setDetail] = useState<QueueJob | null>(null)
  const overview = useQuery({ queryKey: ['queue', 'overview'], queryFn: () => api.get<Overview>('/queue/overview'), refetchInterval: 5000 })
  const query = useQuery({
    queryKey: ['queue', 'list', paging.page, paging.pageSize, filters],
    queryFn: () => api.get<Page<QueueJob>>('/queue', { page: paging.page, page_size: paging.pageSize, ...filters }),
    placeholderData: keepPreviousData,
    refetchInterval: 5000,
  })
  const filter = (patch: Partial<typeof filters>) => {
    paging.reset()
    setSelected(new Set())
    setFilters((f) => ({ ...f, ...patch }))
  }
  const after = (message: string) => {
    toast.success(message)
    setSelected(new Set())
    queryClient.invalidateQueries({ queryKey: ['queue'] })
  }
  const retry = useMutation({
    mutationFn: (ids: number[]) => api.post<number>('/queue/retry', { ids }),
    onSuccess: (count) => after(fmt(s.retried, { count })),
    onError: (e) => toast.error(errorMessage(e)),
  })
  const remove = useMutation({
    mutationFn: (ids: number[]) => api.del('/queue', { ids }),
    onSuccess: () => after(t.common.deleted),
    onError: (e) => toast.error(errorMessage(e)),
  })
  const ids = [...selected] as number[]
  const columns: Column<QueueJob>[] = [
    { id: 'id', header: 'ID', className: 'w-16', cell: (j) => <span className="text-muted-foreground">{j.id}</span> },
    { id: 'task', header: s.task, fixed: true, cell: (j) => <span className="font-mono text-xs">{j.task}</span> },
    { id: 'status', header: s.status, cell: (j) => <Badge variant="outline" className={COLOR[j.status]}>{s.statuses[j.status]}</Badge> },
    { id: 'priority', header: s.priority, className: 'w-20', cell: (j) => <span className="tabular-nums text-muted-foreground">{j.priority}</span> },
    { id: 'attempts', header: s.attempts, cell: (j) => `${j.attempts} / ${j.max_attempts}` },
    { id: 'message', header: s.message, cell: (j) => <span className="line-clamp-1 max-w-md text-muted-foreground">{j.message ?? '–'}</span> },
    { id: 'created', header: t.common.created, cell: (j) => <span className="text-muted-foreground">{formatTime(j.created_at)}</span> },
    {
      id: 'actions',
      header: t.common.actions,
      fixed: true,
      cell: (j) =>
        can('system:queue:retry') && j.status === 'failed' && j.payload !== null && (
          <Button variant="ghost" size="sm" disabled={retry.isPending} onClick={(e) => { e.stopPropagation(); retry.mutate([j.id]) }}><RotateCcw /> {s.retry}</Button>
        ),
    },
  ]
  return (
    <>
      <PageHeader title={s.title} description={s.description} />
      <div className="mb-4 grid grid-cols-2 gap-4 lg:grid-cols-4">
        {STATUSES.map((status) => (
          <Card key={status}>
            <CardContent>
              <p className="text-sm text-muted-foreground">{s.statuses[status]}</p>
              <p className={`text-2xl font-semibold tabular-nums ${status === 'failed' && overview.data?.failed ? COLOR.failed : ''}`}>{overview.data?.[status] ?? '–'}</p>
            </CardContent>
          </Card>
        ))}
      </div>
      <Card>
        <CardContent>
          <DataTable
            id="queue"
            columns={columns}
            rows={query.data?.list}
            rowKey={(j) => j.id}
            loading={query.isLoading}
            onRefresh={() => queryClient.invalidateQueries({ queryKey: ['queue'] })}
            onRowClick={setDetail}
            pagination={paging.props(query.data?.total ?? 0)}
            selection={can('system:queue:delete') || can('system:queue:retry') ? { selected, onChange: setSelected, disabled: (j) => j.status === 'running' } : undefined}
            filters={
              <>
                <FilterSelect value={filters.status} onChange={(status) => filter({ status })} allLabel={s.allStatus} options={STATUSES.map((value) => ({ value, label: s.statuses[value] }))} />
                <FilterSelect value={filters.task} onChange={(task) => filter({ task })} allLabel={s.allTasks} options={(overview.data?.tasks ?? []).map((x) => ({ value: x.key, label: x.key }))} />
              </>
            }
            batchActions={
              <>
                {can('system:queue:retry') && <Button variant="ghost" size="sm" onClick={() => retry.mutate(ids)}><RotateCcw /> {s.retryFailed}</Button>}
                {can('system:queue:delete') && (
                  <ConfirmButton
                    title={fmt(t.common.batchDeleteConfirm, { count: selected.size })}
                    description={t.common.cannotUndo}
                    onConfirm={() => remove.mutate(ids)}
                    trigger={<Button variant="ghost" size="sm" className="text-destructive"><Trash2 /> {t.common.batchDelete}</Button>}
                  />
                )}
              </>
            }
          />
        </CardContent>
      </Card>
      {detail && <Detail job={detail} onClose={() => setDetail(null)} />}
    </>
  )
}
