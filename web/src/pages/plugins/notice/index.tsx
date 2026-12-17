import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Pencil, Plus } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { ConfirmButton, Field, PageHeader, useForm } from '@/components/common'
import { type Column, DataTable } from '@/components/data-table'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Switch } from '@/components/ui/switch'
import { Textarea } from '@/components/ui/textarea'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { usePermission } from '@/lib/permission'
import { errorMessage, formatTime } from '@/lib/queries'
import { cn } from '@/lib/utils'
import { LEVEL_STYLES } from '@/plugins/notice'
import { type Level, type Notice, useNoticeT } from '@/plugins/notice/messages'

const LEVELS: Level[] = ['info', 'success', 'warning', 'danger']

/** `2026-12-14T08:00:00Z` → the `datetime-local` input's local `2026-12-14T16:00`. */
function toLocalInput(iso: string | null) {
  if (!iso) return ''
  const d = new Date(iso)
  return new Date(d.getTime() - d.getTimezoneOffset() * 60_000).toISOString().slice(0, 16)
}

function NoticeDialog({ notice, onClose }: { notice: Notice | null; onClose: () => void }) {
  const t = useNoticeT()
  const common = useT().common
  const queryClient = useQueryClient()
  const form = useForm({
    title: notice?.title ?? '',
    content: notice?.content ?? '',
    level: notice?.level ?? ('info' as Level),
    published: notice?.published ?? true,
    expires: toLocalInput(notice?.expires_at ?? null),
  })
  const save = useMutation({
    mutationFn: () => {
      const { expires, ...rest } = form.value
      const body = { ...rest, expires_at: expires ? new Date(expires).toISOString() : null }
      return notice ? api.put(`/plugins/notice/notices/${notice.id}`, body) : api.post('/plugins/notice/notices', body)
    },
    onSuccess: () => {
      toast.success(notice ? common.updated : common.created_ok)
      queryClient.invalidateQueries({ queryKey: ['notices'] })
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent>
        <DialogHeader><DialogTitle>{notice ? t.edit : t.new}</DialogTitle></DialogHeader>
        <form id="notice-form" className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
          <Field label={t.titleLabel} htmlFor="n-title">
            <Input id="n-title" value={form.value.title} onChange={(e) => form.set('title', e.target.value)} required />
          </Field>
          <Field label={t.content} htmlFor="n-content">
            <Textarea id="n-content" value={form.value.content} onChange={(e) => form.set('content', e.target.value)} />
          </Field>
          <Field label={t.level}>
            <div className="flex flex-wrap gap-2">
              {LEVELS.map((l) => {
                const { box, icon: Icon } = LEVEL_STYLES[l]
                return (
                  <button
                    key={l}
                    type="button"
                    aria-pressed={form.value.level === l}
                    onClick={() => form.set('level', l)}
                    className={cn('flex items-center gap-1.5 rounded-md border px-2.5 py-1 text-sm transition', box, form.value.level === l ? 'ring-2 ring-ring' : 'opacity-70 hover:opacity-100')}
                  >
                    <Icon className="size-3.5" /> {t.levels[l]}
                  </button>
                )
              })}
            </div>
          </Field>
          <Field label={t.expiresAt} htmlFor="n-exp">
            <Input id="n-exp" type="datetime-local" value={form.value.expires} onChange={(e) => form.set('expires', e.target.value)} />
            <p className="text-xs text-muted-foreground">{t.expiresHint}</p>
          </Field>
          <Label className="font-normal">
            <Switch checked={form.value.published} onCheckedChange={(on) => form.set('published', on)} />
            {t.publishedHint}
          </Label>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{common.cancel}</Button>
          <Button type="submit" form="notice-form" disabled={save.isPending}>{common.save}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default function NoticesPage() {
  const t = useNoticeT()
  const common = useT().common
  const can = usePermission()
  const queryClient = useQueryClient()
  const [editing, setEditing] = useState<{ notice: Notice | null } | null>(null)
  const query = useQuery({ queryKey: ['notices', 'all'], queryFn: () => api.get<Notice[]>('/plugins/notice/notices') })
  const remove = useMutation({
    mutationFn: (id: number) => api.del(`/plugins/notice/notices/${id}`),
    onSuccess: () => {
      toast.success(common.deleted)
      queryClient.invalidateQueries({ queryKey: ['notices'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const columns: Column<Notice>[] = [
    {
      id: 'title',
      header: t.titleLabel,
      fixed: true,
      cell: (n) => {
        const { box, icon: Icon } = LEVEL_STYLES[n.level] ?? LEVEL_STYLES.info
        return (
          <div className="flex items-start gap-2">
            <span className={cn('mt-0.5 grid size-6 shrink-0 place-items-center rounded-md border', box)}><Icon className="size-3.5" /></span>
            <div className="grid min-w-0 leading-tight">
              <span className="font-medium">{n.title}</span>
              <span className="line-clamp-1 max-w-96 text-xs text-muted-foreground">{n.content}</span>
            </div>
          </div>
        )
      },
    },
    { id: 'level', header: t.level, cell: (n) => <Badge variant="outline">{t.levels[n.level]}</Badge> },
    { id: 'published', header: t.published, cell: (n) => (n.published ? <Badge variant="secondary">{common.enabled}</Badge> : <Badge variant="outline">{common.disabled}</Badge>) },
    { id: 'expires', header: t.expiresAt, cell: (n) => <span className="text-muted-foreground">{n.expires_at ? formatTime(n.expires_at) : t.never}</span> },
    { id: 'created', header: common.created, cell: (n) => <span className="text-muted-foreground">{formatTime(n.created_at)}</span> },
    {
      id: 'actions',
      header: common.actions,
      fixed: true,
      className: 'w-24 text-right',
      cell: (n) => (
        <div className="flex justify-end">
          {can('plugin:notice:edit') && (
            <Button variant="ghost" size="icon-sm" aria-label={common.edit} title={common.edit} onClick={() => setEditing({ notice: n })}><Pencil /></Button>
          )}
          {can('plugin:notice:delete') && <ConfirmButton title={fmt(t.deleteConfirm, { name: n.title })} onConfirm={() => remove.mutate(n.id)} />}
        </div>
      ),
    },
  ]
  return (
    <>
      <PageHeader title={t.title} description={t.description} />
      <Card>
        <CardContent>
          <DataTable
            id="notices"
            columns={columns}
            rows={query.data}
            rowKey={(n) => n.id}
            loading={query.isFetching}
            onRefresh={() => query.refetch()}
            actions={can('plugin:notice:create') && <Button size="sm" onClick={() => setEditing({ notice: null })}><Plus /> {t.new}</Button>}
          />
        </CardContent>
      </Card>
      {editing && <NoticeDialog notice={editing.notice} onClose={() => setEditing(null)} />}
    </>
  )
}
