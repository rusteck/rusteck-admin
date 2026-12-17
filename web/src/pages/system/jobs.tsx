import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { CircleCheck, CircleX, History, Pencil, Play, Plus } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { ConfirmButton, Field, PageHeader, useForm } from '@/components/common'
import { type Column, DataTable, usePaging } from '@/components/data-table'
import { SearchInput } from '@/components/search-input'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/components/ui/sheet'
import { Switch } from '@/components/ui/switch'
import { Textarea } from '@/components/ui/textarea'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { usePermission } from '@/lib/permission'
import { errorMessage, formatTime } from '@/lib/queries'
import type { Page } from '@/lib/types'
import { useDebounced } from '@/lib/use-debounced'

interface Job {
  id: number
  name: string
  handler: string
  cron: string
  schedule: string
  args: string
  enabled: boolean
  description: string | null
  next_run_at: string | null
  last_run_at: string | null
  last_success: boolean | null
}

interface Handler {
  key: string
  description: string
  args_example: string
}

interface JobRun {
  id: number
  trigger: 'schedule' | 'manual'
  success: boolean
  message: string
  duration_ms: number
  started_at: string
}

const PRESETS = ['*/5 * * * *', '0 * * * *', '0 3 * * *', '0 9 * * 1', '*/30 * * * * *']

function RunStatus({ success }: { success: boolean | null }) {
  const t = useT()
  if (success === null) return <span className="text-muted-foreground">–</span>
  return success ? (
    <Badge variant="secondary" className="text-emerald-700 dark:text-emerald-300"><CircleCheck /> {t.jobs.ok}</Badge>
  ) : (
    <Badge variant="secondary" className="text-red-700 dark:text-red-300"><CircleX /> {t.jobs.failed}</Badge>
  )
}

function CronPreview({ cron }: { cron: string }) {
  const t = useT()
  const value = useDebounced(cron.trim(), 300)
  const preview = useQuery({
    queryKey: ['cron-preview', value],
    queryFn: () => api.get<{ schedule: string; next: string[] }>('/jobs/cron-preview', { cron: value }),
    enabled: value.length > 0,
    retry: false,
  })
  if (!value) return null
  if (preview.isError) return <p className="text-xs text-destructive">{errorMessage(preview.error)}</p>
  if (!preview.data) return null
  return (
    <div className="grid gap-1 rounded-md bg-muted/50 px-3 py-2 text-xs">
      <span className="font-medium">{preview.data.schedule}</span>
      <span className="text-muted-foreground">{t.jobs.nextRuns}: {preview.data.next.slice(0, 3).map((n) => formatTime(n)).join(' · ')}</span>
    </div>
  )
}

function JobDialog({ job, handlers, onClose }: { job: Job | null; handlers: Handler[]; onClose: () => void }) {
  const t = useT()
  const queryClient = useQueryClient()
  const form = useForm({
    name: job?.name ?? '',
    handler: job?.handler ?? handlers[0]?.key ?? '',
    cron: job?.cron ?? '0 3 * * *',
    args: job?.args ?? handlers[0]?.args_example ?? '{}',
    enabled: job?.enabled ?? true,
    description: job?.description ?? '',
  })
  const handler = handlers.find((h) => h.key === form.value.handler)
  const items = handlers.map((h) => ({ value: h.key, label: h.key }))
  const save = useMutation({
    mutationFn: () => (job ? api.put(`/jobs/${job.id}`, form.value) : api.post('/jobs', form.value)),
    onSuccess: () => {
      toast.success(job ? t.common.updated : t.common.created_ok)
      queryClient.invalidateQueries({ queryKey: ['jobs'] })
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader><DialogTitle>{job ? fmt(t.jobs.edit, { name: job.name }) : t.jobs.new}</DialogTitle></DialogHeader>
        <form id="job-form" className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
          <Field label={t.jobs.name} htmlFor="j-name">
            <Input id="j-name" value={form.value.name} onChange={(e) => form.set('name', e.target.value)} required />
          </Field>
          <Field label={t.jobs.handler}>
            <Select
              items={items}
              value={form.value.handler}
              onValueChange={(v) => {
                if (!v) return
                form.set('handler', String(v))
                const next = handlers.find((h) => h.key === v)
                if (next && !job) form.set('args', next.args_example)
              }}
            >
              <SelectTrigger className="w-full font-mono"><SelectValue /></SelectTrigger>
              <SelectContent>
                {handlers.map((h) => <SelectItem key={h.key} value={h.key} className="font-mono">{h.key}</SelectItem>)}
              </SelectContent>
            </Select>
            {handler && <p className="text-xs text-muted-foreground">{handler.description}</p>}
          </Field>
          <Field label={t.jobs.cron} htmlFor="j-cron">
            <Input id="j-cron" className="font-mono" value={form.value.cron} onChange={(e) => form.set('cron', e.target.value)} required />
            <div className="flex flex-wrap gap-1">
              {PRESETS.map((p) => (
                <Button key={p} type="button" variant="outline" size="xs" className="font-mono" onClick={() => form.set('cron', p)}>{p}</Button>
              ))}
            </div>
            <CronPreview cron={form.value.cron} />
          </Field>
          <Field label={t.jobs.args} htmlFor="j-args">
            <Textarea id="j-args" className="min-h-16 font-mono text-xs" value={form.value.args} onChange={(e) => form.set('args', e.target.value)} />
          </Field>
          <Field label={t.jobs.descriptionLabel} htmlFor="j-desc">
            <Input id="j-desc" value={form.value.description} onChange={(e) => form.set('description', e.target.value)} />
          </Field>
          <Label className="font-normal">
            <Switch checked={form.value.enabled} onCheckedChange={(on) => form.set('enabled', on)} />
            {t.jobs.enabledHint}
          </Label>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
          <Button type="submit" form="job-form" disabled={save.isPending}>{t.common.save}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function RunsSheet({ job, onClose }: { job: Job; onClose: () => void }) {
  const t = useT()
  const paging = usePaging(20)
  const query = useQuery({
    queryKey: ['job-runs', job.id, paging.page, paging.pageSize],
    queryFn: () => api.get<Page<JobRun>>(`/jobs/${job.id}/logs`, { page: paging.page, page_size: paging.pageSize }),
    placeholderData: keepPreviousData,
  })
  const columns: Column<JobRun>[] = [
    { id: 'time', header: t.jobs.startedAt, fixed: true, cell: (r) => <span className="whitespace-nowrap">{formatTime(r.started_at)}</span> },
    { id: 'result', header: t.jobs.result, cell: (r) => <RunStatus success={r.success} /> },
    { id: 'trigger', header: t.jobs.trigger, cell: (r) => <Badge variant="outline">{t.jobs.triggers[r.trigger]}</Badge> },
    { id: 'duration', header: t.jobs.duration, className: 'text-right', cell: (r) => <span className="tabular-nums">{r.duration_ms} ms</span> },
    { id: 'message', header: t.jobs.message, cell: (r) => <span className="line-clamp-2 text-xs text-muted-foreground">{r.message}</span> },
  ]
  return (
    <Sheet open onOpenChange={(open) => !open && onClose()}>
      <SheetContent className="overflow-y-auto sm:max-w-2xl">
        <SheetHeader>
          <SheetTitle>{fmt(t.jobs.runsOf, { name: job.name })}</SheetTitle>
          <SheetDescription className="font-mono">{job.handler} · {job.cron}</SheetDescription>
        </SheetHeader>
        <div className="px-4 pb-4">
          <DataTable
            id="job-runs"
            columns={columns}
            rows={query.data?.list}
            rowKey={(r) => r.id}
            loading={query.isFetching}
            onRefresh={() => query.refetch()}
            pagination={paging.props(query.data?.total ?? 0)}
          />
        </div>
      </SheetContent>
    </Sheet>
  )
}

export default function JobsPage() {
  const t = useT()
  const can = usePermission()
  const queryClient = useQueryClient()
  const [keyword, setKeyword] = useState('')
  const [editing, setEditing] = useState<{ job: Job | null } | null>(null)
  const [runs, setRuns] = useState<Job | null>(null)
  const query = useQuery({ queryKey: ['jobs', keyword], queryFn: () => api.get<Job[]>('/jobs', { keyword }), refetchInterval: 15_000 })
  const { data: handlers = [] } = useQuery({ queryKey: ['job-handlers'], queryFn: () => api.get<Handler[]>('/jobs/handlers') })
  const refresh = () => queryClient.invalidateQueries({ queryKey: ['jobs'] })

  const run = useMutation({
    mutationFn: (job: Job) => api.post<JobRun>(`/jobs/${job.id}/run`),
    onSuccess: (r) => {
      if (r.success) toast.success(r.message)
      else toast.error(r.message)
      refresh()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const toggle = useMutation({
    mutationFn: (job: Job) => api.put(`/jobs/${job.id}`, { ...job, enabled: !job.enabled }),
    onSuccess: refresh,
    onError: (e) => toast.error(errorMessage(e)),
  })
  const remove = useMutation({
    mutationFn: (id: number) => api.del(`/jobs/${id}`),
    onSuccess: () => {
      toast.success(t.common.deleted)
      refresh()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })

  const columns: Column<Job>[] = [
    {
      id: 'name',
      header: t.jobs.name,
      fixed: true,
      cell: (j) => (
        <div className="grid leading-tight">
          <span className="font-medium">{j.name}</span>
          <code className="font-mono text-xs text-muted-foreground">{j.handler}</code>
        </div>
      ),
    },
    {
      id: 'cron',
      header: t.jobs.cron,
      cell: (j) => (
        <div className="grid leading-tight">
          <code className="font-mono text-xs">{j.cron}</code>
          <span className="text-xs text-muted-foreground">{j.schedule}</span>
        </div>
      ),
    },
    {
      id: 'enabled',
      header: t.users.status,
      cell: (j) => (
        <Switch
          checked={j.enabled}
          disabled={!can('system:job:edit') || toggle.isPending}
          onCheckedChange={() => toggle.mutate(j)}
          aria-label={t.jobs.enabledHint}
        />
      ),
    },
    { id: 'next', header: t.jobs.nextRun, cell: (j) => <span className="text-muted-foreground">{j.next_run_at ? formatTime(j.next_run_at) : '–'}</span> },
    {
      id: 'last',
      header: t.jobs.lastRun,
      cell: (j) => (
        <div className="flex items-center gap-2">
          <RunStatus success={j.last_success} />
          {j.last_run_at && <span className="text-xs text-muted-foreground">{formatTime(j.last_run_at)}</span>}
        </div>
      ),
    },
    { id: 'args', header: t.jobs.args, defaultHidden: true, cell: (j) => <code className="font-mono text-xs">{j.args}</code> },
    {
      id: 'actions',
      header: t.common.actions,
      fixed: true,
      className: 'w-40 text-right',
      cell: (j) => (
        <div className="flex justify-end">
          {can('system:job:run') && (
            <Button variant="ghost" size="icon-sm" aria-label={t.jobs.runNow} title={t.jobs.runNow} disabled={run.isPending} onClick={() => run.mutate(j)}>
              <Play />
            </Button>
          )}
          <Button variant="ghost" size="icon-sm" aria-label={t.jobs.runs} title={t.jobs.runs} onClick={() => setRuns(j)}><History /></Button>
          {can('system:job:edit') && (
            <Button variant="ghost" size="icon-sm" aria-label={t.common.edit} title={t.common.edit} onClick={() => setEditing({ job: j })}><Pencil /></Button>
          )}
          {can('system:job:delete') && (
            <ConfirmButton title={fmt(t.jobs.deleteConfirm, { name: j.name })} onConfirm={() => remove.mutate(j.id)} />
          )}
        </div>
      ),
    },
  ]

  return (
    <>
      <PageHeader title={t.jobs.title} description={t.jobs.description} />
      <Card>
        <CardContent>
          <DataTable
            id="jobs"
            columns={columns}
            rows={query.data}
            rowKey={(j) => j.id}
            loading={query.isFetching}
            onRefresh={() => query.refetch()}
            filters={<SearchInput value={keyword} onChange={setKeyword} placeholder={t.common.search} />}
            actions={can('system:job:create') && <Button size="sm" onClick={() => setEditing({ job: null })}><Plus /> {t.jobs.new}</Button>}
          />
        </CardContent>
      </Card>
      {editing && <JobDialog job={editing.job} handlers={handlers} onClose={() => setEditing(null)} />}
      {runs && <RunsSheet job={runs} onClose={() => setRuns(null)} />}
    </>
  )
}
