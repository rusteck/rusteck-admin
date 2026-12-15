import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { CircleCheck, CircleDot, Trash2 } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { ConfirmButton, PageHeader } from '@/components/common'
import { type Column, DataTable, usePaging } from '@/components/data-table'
import { FilterSelect } from '@/components/filter-select'
import { SearchInput } from '@/components/search-input'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Label } from '@/components/ui/label'
import { Sheet, SheetContent, SheetDescription, SheetFooter, SheetHeader, SheetTitle } from '@/components/ui/sheet'
import { Textarea } from '@/components/ui/textarea'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { usePermission } from '@/lib/permission'
import { errorMessage, formatTime } from '@/lib/queries'
import type { Page } from '@/lib/types'

interface ErrorLog {
  id: number
  level: 'error' | 'panic'
  message: string
  method: string
  path: string
  user_id: number | null
  username: string | null
  resolved: boolean
  note: string | null
  resolved_at: string | null
  created_at: string
}

function LevelBadge({ level }: { level: ErrorLog['level'] }) {
  return <Badge variant={level === 'panic' ? 'destructive' : 'outline'} className="font-mono uppercase">{level}</Badge>
}

function StatusBadge({ log }: { log: ErrorLog }) {
  const t = useT()
  return log.resolved ? (
    <Badge variant="secondary" className="text-emerald-600 dark:text-emerald-400"><CircleCheck /> {t.errorLogs.resolved}</Badge>
  ) : (
    <Badge variant="outline" className="text-amber-600 dark:text-amber-400"><CircleDot /> {t.errorLogs.open}</Badge>
  )
}

function Detail({ log, onClose }: { log: ErrorLog; onClose: () => void }) {
  const t = useT()
  const s = t.errorLogs
  const can = usePermission()
  const queryClient = useQueryClient()
  const [note, setNote] = useState(log.note ?? '')
  const save = useMutation({
    mutationFn: (resolved: boolean) => api.put(`/error-logs/${log.id}`, { resolved, note }),
    onSuccess: (_, resolved) => {
      toast.success(resolved ? s.markedResolved : s.reopened)
      queryClient.invalidateQueries({ queryKey: ['error-logs'] })
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const rows: [string, React.ReactNode][] = [
    [s.level, <LevelBadge key="l" level={log.level} />],
    [s.status, <StatusBadge key="s" log={log} />],
    [t.logs.user, log.username ?? '–'],
    [t.logs.time, formatTime(log.created_at)],
    ...(log.resolved_at ? [[s.resolvedAt, formatTime(log.resolved_at)] as [string, React.ReactNode]] : []),
  ]
  return (
    <Sheet open onOpenChange={(open) => !open && onClose()}>
      <SheetContent className="overflow-y-auto sm:max-w-xl">
        <SheetHeader>
          <SheetTitle>{fmt(s.detailTitle, { id: log.id })}</SheetTitle>
          <SheetDescription className="font-mono">{log.method} {log.path}</SheetDescription>
        </SheetHeader>
        <dl className="grid grid-cols-[6rem_1fr] gap-x-4 gap-y-3 px-4 text-sm">
          {rows.map(([k, v]) => (
            <div key={k} className="contents">
              <dt className="text-muted-foreground">{k}</dt>
              <dd>{v}</dd>
            </div>
          ))}
        </dl>
        <div className="grid gap-4 px-4">
          <div className="grid gap-1.5">
            <Label>{s.message}</Label>
            <pre className="max-h-80 overflow-auto rounded-md bg-muted p-3 font-mono text-xs break-all whitespace-pre-wrap">{log.message}</pre>
          </div>
          <div className="grid gap-1.5">
            <Label htmlFor="err-note">{s.note}</Label>
            <Textarea id="err-note" rows={3} placeholder={s.notePlaceholder} value={note} onChange={(e) => setNote(e.target.value)} disabled={!can('system:error-log:edit')} />
          </div>
        </div>
        {can('system:error-log:edit') && (
          <SheetFooter className="flex-row justify-end">
            {log.resolved ? (
              <Button variant="outline" disabled={save.isPending} onClick={() => save.mutate(false)}>{s.reopen}</Button>
            ) : (
              <Button disabled={save.isPending} onClick={() => save.mutate(true)}><CircleCheck /> {s.markResolved}</Button>
            )}
          </SheetFooter>
        )}
      </SheetContent>
    </Sheet>
  )
}

export default function ErrorLogsPage() {
  const t = useT()
  const s = t.errorLogs
  const can = usePermission()
  const queryClient = useQueryClient()
  const paging = usePaging(20)
  const [filters, setFilters] = useState({ keyword: '', status: 'open', level: '' })
  const [selected, setSelected] = useState<Set<number | string>>(new Set())
  const [detail, setDetail] = useState<ErrorLog | null>(null)
  const query = useQuery({
    queryKey: ['error-logs', paging.page, paging.pageSize, filters],
    queryFn: () => api.get<Page<ErrorLog>>('/error-logs', { page: paging.page, page_size: paging.pageSize, ...filters }),
    placeholderData: keepPreviousData,
  })
  const filter = (patch: Partial<typeof filters>) => {
    paging.reset()
    setSelected(new Set())
    setFilters((f) => ({ ...f, ...patch }))
  }
  const remove = useMutation({
    mutationFn: (ids: number[]) => api.del('/error-logs', { ids }),
    onSuccess: () => {
      toast.success(t.common.deleted)
      setSelected(new Set())
      queryClient.invalidateQueries({ queryKey: ['error-logs'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const columns: Column<ErrorLog>[] = [
    { id: 'level', header: s.level, className: 'w-24', cell: (l) => <LevelBadge level={l.level} /> },
    {
      id: 'message',
      header: s.message,
      fixed: true,
      cell: (l) => (
        <div className="grid max-w-xl gap-0.5 leading-tight">
          <span className="line-clamp-1 font-mono text-xs">{l.message}</span>
          <span className="font-mono text-xs text-muted-foreground">{l.method} {l.path}</span>
        </div>
      ),
    },
    { id: 'user', header: t.logs.user, cell: (l) => l.username ?? <span className="text-muted-foreground">–</span> },
    { id: 'status', header: s.status, cell: (l) => <StatusBadge log={l} /> },
    { id: 'note', header: s.note, defaultHidden: true, cell: (l) => <span className="line-clamp-1 max-w-64 text-muted-foreground">{l.note ?? '–'}</span> },
    { id: 'time', header: t.logs.time, cell: (l) => <span className="text-muted-foreground">{formatTime(l.created_at)}</span> },
  ]
  return (
    <>
      <PageHeader title={s.title} description={s.description} />
      <Card>
        <CardContent>
          <DataTable
            id="error-logs"
            columns={columns}
            rows={query.data?.list}
            rowKey={(l) => l.id}
            loading={query.isFetching}
            onRefresh={() => query.refetch()}
            onRowClick={setDetail}
            pagination={paging.props(query.data?.total ?? 0)}
            selection={can('system:error-log:delete') ? { selected, onChange: setSelected } : undefined}
            filters={
              <>
                <SearchInput value={filters.keyword} onChange={(keyword) => filter({ keyword })} placeholder={s.searchPlaceholder} />
                <FilterSelect
                  value={filters.status}
                  onChange={(status) => filter({ status })}
                  allLabel={s.allStatus}
                  options={[{ value: 'open', label: s.open }, { value: 'resolved', label: s.resolved }]}
                />
                <FilterSelect
                  value={filters.level}
                  onChange={(level) => filter({ level })}
                  allLabel={s.allLevels}
                  className="w-32"
                  options={[{ value: 'error', label: 'ERROR' }, { value: 'panic', label: 'PANIC' }]}
                />
              </>
            }
            batchActions={
              <ConfirmButton
                title={fmt(t.common.batchDeleteConfirm, { count: selected.size })}
                onConfirm={() => remove.mutate([...selected] as number[])}
                trigger={<Button variant="ghost" size="sm" className="text-destructive"><Trash2 /> {t.common.batchDelete}</Button>}
              />
            }
          />
        </CardContent>
      </Card>
      {detail && <Detail key={detail.id} log={detail} onClose={() => setDetail(null)} />}
    </>
  )
}
