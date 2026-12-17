import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Globe, Lock, Pencil, Plus, Trash2 } from 'lucide-react'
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
import { Switch } from '@/components/ui/switch'
import { Textarea } from '@/components/ui/textarea'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { usePermission } from '@/lib/permission'
import { errorMessage, formatTime } from '@/lib/queries'
import type { Page } from '@/lib/types'

interface Param {
  id: number
  key: string
  name: string
  value: string
  description: string | null
  public: boolean
  updated_at: string
}

function ParamDialog({ param, onClose }: { param: Param | null; onClose: () => void }) {
  const t = useT()
  const queryClient = useQueryClient()
  const form = useForm({
    key: param?.key ?? '',
    name: param?.name ?? '',
    value: param?.value ?? '',
    description: param?.description ?? '',
    public: param?.public ?? false,
  })
  const save = useMutation({
    mutationFn: () => (param ? api.put(`/params/${param.id}`, form.value) : api.post('/params', form.value)),
    onSuccess: () => {
      toast.success(param ? t.common.updated : t.common.created_ok)
      queryClient.invalidateQueries({ queryKey: ['params'] })
      queryClient.invalidateQueries({ queryKey: ['site'] })
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent>
        <DialogHeader><DialogTitle>{param ? t.params.edit : t.params.new}</DialogTitle></DialogHeader>
        <form id="param-form" className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
          <div className="grid grid-cols-2 gap-4">
            <Field label={t.params.key} htmlFor="p-key">
              <Input id="p-key" className="font-mono" placeholder="site.name" value={form.value.key} onChange={(e) => form.set('key', e.target.value)} required />
            </Field>
            <Field label={t.params.name} htmlFor="p-name">
              <Input id="p-name" value={form.value.name} onChange={(e) => form.set('name', e.target.value)} required />
            </Field>
          </div>
          <Field label={t.params.value} htmlFor="p-value">
            <Textarea id="p-value" className="font-mono" value={form.value.value} onChange={(e) => form.set('value', e.target.value)} />
          </Field>
          <Field label={t.params.descriptionLabel} htmlFor="p-desc">
            <Input id="p-desc" value={form.value.description} onChange={(e) => form.set('description', e.target.value)} />
          </Field>
          <div className="grid gap-1">
            <Label className="font-normal">
              <Switch checked={form.value.public} onCheckedChange={(on) => form.set('public', on)} />
              {t.params.public}
            </Label>
            <p className="text-xs text-muted-foreground">{t.params.publicHint}</p>
          </div>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
          <Button type="submit" form="param-form" disabled={save.isPending}>{t.common.save}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default function ParamsPage() {
  const t = useT()
  const can = usePermission()
  const queryClient = useQueryClient()
  const paging = usePaging(20)
  const [keyword, setKeyword] = useState('')
  const [selected, setSelected] = useState<Set<number | string>>(new Set())
  const [editing, setEditing] = useState<{ param: Param | null } | null>(null)
  const query = useQuery({
    queryKey: ['params', paging.page, paging.pageSize, keyword],
    queryFn: () => api.get<Page<Param>>('/params', { page: paging.page, page_size: paging.pageSize, keyword }),
    placeholderData: keepPreviousData,
  })
  const remove = useMutation({
    mutationFn: (ids: number[]) => api.del('/params', { ids }),
    onSuccess: () => {
      toast.success(t.common.deleted)
      setSelected(new Set())
      queryClient.invalidateQueries({ queryKey: ['params'] })
      queryClient.invalidateQueries({ queryKey: ['site'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const columns: Column<Param>[] = [
    {
      id: 'key',
      header: t.params.key,
      fixed: true,
      cell: (p) => (
        <div className="grid leading-tight">
          <code className="font-mono text-xs font-medium">{p.key}</code>
          <span className="text-xs text-muted-foreground">{p.name}</span>
        </div>
      ),
    },
    { id: 'value', header: t.params.value, cell: (p) => <span className="line-clamp-2 max-w-80 font-mono text-xs break-all">{p.value || <span className="text-muted-foreground">–</span>}</span> },
    {
      id: 'public',
      header: t.params.public,
      cell: (p) =>
        p.public ? <Badge variant="secondary"><Globe /> {t.params.public}</Badge> : <Badge variant="outline"><Lock /></Badge>,
    },
    { id: 'description', header: t.params.descriptionLabel, defaultHidden: true, cell: (p) => <span className="text-muted-foreground">{p.description ?? '–'}</span> },
    { id: 'updated', header: t.common.modified, cell: (p) => <span className="text-muted-foreground">{formatTime(p.updated_at)}</span> },
    {
      id: 'actions',
      header: t.common.actions,
      fixed: true,
      className: 'w-24 text-right',
      cell: (p) => (
        <div className="flex justify-end">
          {can('system:param:edit') && (
            <Button variant="ghost" size="icon-sm" aria-label={t.common.edit} title={t.common.edit} onClick={() => setEditing({ param: p })}><Pencil /></Button>
          )}
          {can('system:param:delete') && <ConfirmButton title={fmt(t.params.deleteConfirm, { name: p.key })} onConfirm={() => remove.mutate([p.id])} />}
        </div>
      ),
    },
  ]
  return (
    <>
      <PageHeader title={t.params.title} description={t.params.description} />
      <Card>
        <CardContent>
          <DataTable
            id="params"
            columns={columns}
            rows={query.data?.list}
            rowKey={(p) => p.id}
            loading={query.isFetching}
            onRefresh={() => query.refetch()}
            pagination={paging.props(query.data?.total ?? 0)}
            selection={can('system:param:delete') ? { selected, onChange: setSelected } : undefined}
            filters={<SearchInput value={keyword} onChange={(k) => { paging.reset(); setKeyword(k) }} placeholder={t.common.search} />}
            actions={can('system:param:create') && <Button size="sm" onClick={() => setEditing({ param: null })}><Plus /> {t.params.new}</Button>}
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
      {editing && <ParamDialog param={editing.param} onClose={() => setEditing(null)} />}
    </>
  )
}
