import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Trash2 } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { ExportButton } from '@/components/export-button'
import { ConfirmButton, MethodBadge, PageHeader } from '@/components/common'
import { JsonBlock } from '@/components/json-block'
import { type Column, DataTable, usePaging } from '@/components/data-table'
import { FilterSelect } from '@/components/filter-select'
import { SearchInput } from '@/components/search-input'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/components/ui/sheet'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { dayBound } from '@/lib/time'
import { usePermission } from '@/lib/permission'
import { errorMessage, formatTime } from '@/lib/queries'
import type { OperationLog, Page } from '@/lib/types'

const METHODS = ['POST', 'PUT', 'PATCH', 'DELETE']

export function StatusBadge({ status }: { status: number }) {
  const tone =
    status >= 500
      ? 'bg-rose-500/15 text-rose-700 dark:text-rose-300'
      : status >= 400
        ? 'bg-amber-500/15 text-amber-700 dark:text-amber-300'
        : 'bg-emerald-500/15 text-emerald-700 dark:text-emerald-300'
  return <Badge variant="secondary" className={`font-mono ${tone}`}>{status}</Badge>
}

function LogDetail({ log, onClose }: { log: OperationLog; onClose: () => void }) {
  const t = useT()
  const rows: [string, React.ReactNode][] = [
    [t.logs.user, log.username ?? '–'],
    [t.logs.method, <MethodBadge key="m" method={log.method} />],
    [t.logs.path, <code key="p" className="font-mono text-xs break-all">{log.path}</code>],
    [t.logs.status, <StatusBadge key="s" status={log.status} />],
    [t.logs.latency, `${log.latency_ms} ms`],
    [t.logs.ip, log.ip ?? '–'],
    [t.logs.time, formatTime(log.created_at)],
    [t.logs.userAgent, <span key="ua" className="text-xs break-all text-muted-foreground">{log.user_agent ?? '–'}</span>],
  ]
  return (
    <Sheet open onOpenChange={(open) => !open && onClose()}>
      <SheetContent className="overflow-y-auto sm:max-w-lg">
        <SheetHeader>
          <SheetTitle>{fmt(t.logs.detailTitle, { id: log.id })}</SheetTitle>
          <SheetDescription>{log.method} {log.path}</SheetDescription>
        </SheetHeader>
        <dl className="grid grid-cols-[6rem_1fr] gap-x-4 gap-y-3 px-4 text-sm">
          {rows.map(([k, v]) => (
            <div key={k} className="contents">
              <dt className="text-muted-foreground">{k}</dt>
              <dd>{v}</dd>
            </div>
          ))}
        </dl>
        <div className="grid gap-4 overflow-y-auto px-4 pb-4">
          <JsonBlock label={t.logs.requestBody} text={log.request_body} />
          <JsonBlock label={t.logs.responseBody} text={log.response_body} />
        </div>
      </SheetContent>
    </Sheet>
  )
}

export default function LogsPage() {
  const t = useT()
  const queryClient = useQueryClient()
  const can = usePermission()
  const paging = usePaging(20)
  const [filters, setFilters] = useState({ keyword: '', method: '', result: '', from: '', to: '' })
  const [selected, setSelected] = useState<Set<number | string>>(new Set())
  const [detail, setDetail] = useState<OperationLog | null>(null)

  const query = useQuery({
    queryKey: ['logs', paging.page, paging.pageSize, filters],
    queryFn: () =>
      api.get<Page<OperationLog>>('/operation-logs', {
        page: paging.page,
        page_size: paging.pageSize,
        keyword: filters.keyword,
        method: filters.method,
        result: filters.result,
        start: dayBound(filters.from),
        end: dayBound(filters.to, true),
      }),
    placeholderData: keepPreviousData,
  })
  const filter = (patch: Partial<typeof filters>) => {
    paging.reset()
    setSelected(new Set())
    setFilters((f) => ({ ...f, ...patch }))
  }
  const remove = useMutation({
    mutationFn: (ids: number[]) => api.del<number>('/operation-logs', { ids }),
    onSuccess: (n) => {
      toast.success(fmt(t.logs.deletedCount, { count: n }))
      setSelected(new Set())
      queryClient.invalidateQueries({ queryKey: ['logs'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })

  const columns: Column<OperationLog>[] = [
    { id: 'user', header: t.logs.user, cell: (l) => <span className="font-medium">{l.username ?? '–'}</span> },
    { id: 'method', header: t.logs.method, className: 'w-24', cell: (l) => <MethodBadge method={l.method} /> },
    { id: 'path', header: t.logs.path, fixed: true, cell: (l) => <code className="font-mono text-xs">{l.path}</code> },
    { id: 'status', header: t.logs.status, cell: (l) => <StatusBadge status={l.status} /> },
    { id: 'latency', header: t.logs.latency, cell: (l) => <span className="tabular-nums">{l.latency_ms} ms</span> },
    { id: 'ip', header: t.logs.ip, cell: (l) => <span className="text-muted-foreground">{l.ip ?? '–'}</span> },
    { id: 'ua', header: t.logs.userAgent, defaultHidden: true, cell: (l) => <span className="line-clamp-1 max-w-64 text-xs text-muted-foreground">{l.user_agent ?? '–'}</span> },
    { id: 'time', header: t.logs.time, cell: (l) => <span className="text-muted-foreground">{formatTime(l.created_at)}</span> },
  ]

  return (
    <>
      <PageHeader title={t.logs.title} description={t.logs.description} />
      <Card>
        <CardContent>
          <DataTable
            id="logs"
            columns={columns}
            rows={query.data?.list}
            rowKey={(l) => l.id}
            loading={query.isFetching}
            onRefresh={() => query.refetch()}
            pagination={paging.props(query.data?.total ?? 0)}
            selection={can('system:log:delete') ? { selected, onChange: setSelected } : undefined}
            onRowClick={setDetail}
            filters={
              <>
                <SearchInput value={filters.keyword} onChange={(keyword) => filter({ keyword })} placeholder={t.logs.searchPlaceholder} />
                <FilterSelect value={filters.method} onChange={(method) => filter({ method })} allLabel={t.apiAdmin.allMethods} className="w-32" options={METHODS.map((m) => ({ value: m, label: m }))} />
                <FilterSelect
                  value={filters.result}
                  onChange={(result) => filter({ result })}
                  allLabel={t.logs.allResults}
                  className="w-32"
                  options={[{ value: 'success', label: t.logs.success }, { value: 'error', label: t.logs.failed }]}
                />
                <div className="flex items-center gap-1">
                  <Input type="date" aria-label={t.logs.from} title={t.logs.from} className="w-36" value={filters.from} onChange={(e) => filter({ from: e.target.value })} />
                  <span className="text-muted-foreground">–</span>
                  <Input type="date" aria-label={t.logs.to} title={t.logs.to} className="w-36" value={filters.to} onChange={(e) => filter({ to: e.target.value })} />
                </div>
              </>
            }
            actions={can('system:log:export') && <ExportButton path="/operation-logs/export" query={{ keyword: filters.keyword, method: filters.method, result: filters.result, start: dayBound(filters.from), end: dayBound(filters.to, true) }} />}
            batchActions={
              <ConfirmButton
                title={fmt(t.common.batchDeleteConfirm, { count: selected.size })}
                description={t.common.cannotUndo}
                onConfirm={() => remove.mutate([...selected] as number[])}
                trigger={<Button variant="ghost" size="sm" className="text-destructive"><Trash2 /> {t.common.batchDelete}</Button>}
              />
            }
          />
        </CardContent>
      </Card>
      {detail && <LogDetail log={detail} onClose={() => setDetail(null)} />}
    </>
  )
}
