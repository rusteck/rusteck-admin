import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { CircleCheck, CircleX, Trash2 } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { ExportButton } from '@/components/export-button'
import { ConfirmButton, PageHeader } from '@/components/common'
import { type Column, DataTable, usePaging } from '@/components/data-table'
import { FilterSelect } from '@/components/filter-select'
import { SearchInput } from '@/components/search-input'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { fmt, getT, useT } from '@/i18n'
import { api } from '@/lib/api'
import { dayBound } from '@/lib/time'
import { usePermission } from '@/lib/permission'
import { errorMessage, formatTime } from '@/lib/queries'
import type { Page } from '@/lib/types'

interface LoginLog {
  id: number
  user_id: number | null
  username: string
  success: boolean
  message: string
  ip: string | null
  user_agent: string | null
  created_at: string
}

export default function LoginLogsPage() {
  const t = useT()
  const can = usePermission()
  const queryClient = useQueryClient()
  const paging = usePaging(20)
  const [filters, setFilters] = useState({ keyword: '', result: '', from: '', to: '' })
  const [selected, setSelected] = useState<Set<number | string>>(new Set())
  const query = useQuery({
    queryKey: ['login-logs', paging.page, paging.pageSize, filters],
    queryFn: () =>
      api.get<Page<LoginLog>>('/login-logs', {
        page: paging.page,
        page_size: paging.pageSize,
        keyword: filters.keyword,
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
    mutationFn: (ids: number[]) => api.del<number>('/login-logs', { ids }),
    onSuccess: (n) => {
      toast.success(fmt(t.logs.deletedCount, { count: n }))
      setSelected(new Set())
      queryClient.invalidateQueries({ queryKey: ['login-logs'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })

  const columns: Column<LoginLog>[] = [
    { id: 'user', header: t.logs.user, fixed: true, cell: (l) => <span className="font-medium">{l.username || '–'}</span> },
    {
      id: 'result',
      header: t.loginLogs.result,
      cell: (l) =>
        l.success ? (
          <Badge variant="secondary" className="bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"><CircleCheck /> {t.logs.success}</Badge>
        ) : (
          <Badge variant="secondary" className="bg-rose-500/15 text-rose-700 dark:text-rose-300"><CircleX /> {t.logs.failed}</Badge>
        ),
    },
    { id: 'message', header: t.loginLogs.message, cell: (l) => <span className="text-muted-foreground">{l.success ? '–' : (getT().serverErrors[l.message] ?? l.message)}</span> },
    { id: 'ip', header: t.logs.ip, cell: (l) => <span className="font-mono text-xs">{l.ip ?? '–'}</span> },
    { id: 'ua', header: t.logs.userAgent, cell: (l) => <span className="line-clamp-1 max-w-72 text-xs text-muted-foreground" title={l.user_agent ?? ''}>{l.user_agent ?? '–'}</span> },
    { id: 'time', header: t.logs.time, cell: (l) => <span className="text-muted-foreground">{formatTime(l.created_at)}</span> },
  ]

  return (
    <>
      <PageHeader title={t.loginLogs.title} description={t.loginLogs.description} />
      <Card>
        <CardContent>
          <DataTable
            id="login-logs"
            columns={columns}
            rows={query.data?.list}
            rowKey={(l) => l.id}
            loading={query.isFetching}
            onRefresh={() => query.refetch()}
            pagination={paging.props(query.data?.total ?? 0)}
            selection={can('system:login-log:delete') ? { selected, onChange: setSelected } : undefined}
            filters={
              <>
                <SearchInput value={filters.keyword} onChange={(keyword) => filter({ keyword })} placeholder={t.loginLogs.searchPlaceholder} />
                <FilterSelect
                  value={filters.result}
                  onChange={(result) => filter({ result })}
                  allLabel={t.logs.allResults}
                  className="w-32"
                  options={[{ value: 'success', label: t.logs.success }, { value: 'error', label: t.logs.failed }]}
                />
                <div className="flex items-center gap-1">
                  <Input type="date" aria-label={t.logs.from} className="w-36" value={filters.from} onChange={(e) => filter({ from: e.target.value })} />
                  <span className="text-muted-foreground">–</span>
                  <Input type="date" aria-label={t.logs.to} className="w-36" value={filters.to} onChange={(e) => filter({ to: e.target.value })} />
                </div>
              </>
            }
            actions={can('system:login-log:export') && <ExportButton path="/login-logs/export" query={{ keyword: filters.keyword, result: filters.result, start: dayBound(filters.from), end: dayBound(filters.to, true) }} />}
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
    </>
  )
}
