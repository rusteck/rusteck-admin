import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { BookA, Pencil, Plus } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { ConfirmButton, Field, PageHeader, useForm } from '@/components/common'
import { type Column, DataTable } from '@/components/data-table'
import { SearchInput } from '@/components/search-input'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Switch } from '@/components/ui/switch'
import { Textarea } from '@/components/ui/textarea'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { ColorTag, DICT_COLORS } from '@/lib/dict'
import { usePermission } from '@/lib/permission'
import { errorMessage } from '@/lib/queries'
import { cn } from '@/lib/utils'

interface Dict {
  id: number
  name: string
  code: string
  description: string | null
  enabled: boolean
  item_count: number
}

interface Item {
  id: number
  dict_id: number
  label: string
  value: string
  color: string | null
  sort: number
  enabled: boolean
}

function DictDialog({ dict, onClose, onSaved }: { dict: Dict | null; onClose: () => void; onSaved: (id: number) => void }) {
  const t = useT()
  const queryClient = useQueryClient()
  const form = useForm({ name: dict?.name ?? '', code: dict?.code ?? '', description: dict?.description ?? '', enabled: dict?.enabled ?? true })
  const save = useMutation({
    mutationFn: () => (dict ? api.put(`/dicts/${dict.id}`, form.value).then(() => dict.id) : api.post<number>('/dicts', form.value)),
    onSuccess: (id) => {
      toast.success(dict ? t.common.updated : t.common.created_ok)
      queryClient.invalidateQueries({ queryKey: ['dicts'] })
      onSaved(id)
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent>
        <DialogHeader><DialogTitle>{dict ? fmt(t.dicts.edit, { name: dict.name }) : t.dicts.new}</DialogTitle></DialogHeader>
        <form id="dict-form" className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
          <div className="grid grid-cols-2 gap-4">
            <Field label={t.dicts.name} htmlFor="d-name">
              <Input id="d-name" value={form.value.name} onChange={(e) => form.set('name', e.target.value)} required />
            </Field>
            <Field label={t.dicts.code} htmlFor="d-code">
              <Input id="d-code" className="font-mono" placeholder="gender" value={form.value.code} onChange={(e) => form.set('code', e.target.value)} required />
            </Field>
          </div>
          <Field label={t.dicts.descriptionLabel} htmlFor="d-desc">
            <Textarea id="d-desc" value={form.value.description} onChange={(e) => form.set('description', e.target.value)} />
          </Field>
          <Label className="font-normal">
            <Switch checked={form.value.enabled} onCheckedChange={(on) => form.set('enabled', on)} />
            {t.common.enabled}
          </Label>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
          <Button type="submit" form="dict-form" disabled={save.isPending}>{t.common.save}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function ItemDialog({ dictId, item, onClose }: { dictId: number; item: Item | null; onClose: () => void }) {
  const t = useT()
  const queryClient = useQueryClient()
  const form = useForm({
    label: item?.label ?? '',
    value: item?.value ?? '',
    color: item?.color ?? 'default',
    sort: item?.sort ?? 0,
    enabled: item?.enabled ?? true,
  })
  const save = useMutation({
    mutationFn: () => (item ? api.put(`/dict-items/${item.id}`, form.value) : api.post(`/dicts/${dictId}/items`, form.value)),
    onSuccess: () => {
      toast.success(item ? t.common.updated : t.common.created_ok)
      queryClient.invalidateQueries({ queryKey: ['dict-items', dictId] })
      queryClient.invalidateQueries({ queryKey: ['dicts'] })
      queryClient.invalidateQueries({ queryKey: ['dict-options'] })
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent>
        <DialogHeader><DialogTitle>{item ? t.dicts.editItem : t.dicts.newItem}</DialogTitle></DialogHeader>
        <form id="item-form" className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
          <div className="grid grid-cols-2 gap-4">
            <Field label={t.dicts.label} htmlFor="i-label">
              <Input id="i-label" value={form.value.label} onChange={(e) => form.set('label', e.target.value)} required />
            </Field>
            <Field label={t.dicts.value} htmlFor="i-value">
              <Input id="i-value" className="font-mono" value={form.value.value} onChange={(e) => form.set('value', e.target.value)} required />
            </Field>
          </div>
          <Field label={t.dicts.color}>
            <div className="flex flex-wrap gap-2">
              {Object.keys(DICT_COLORS).map((c) => (
                <button
                  key={c}
                  type="button"
                  onClick={() => form.set('color', c)}
                  className={cn('rounded-md p-0.5 ring-offset-background transition', form.value.color === c && 'ring-2 ring-ring ring-offset-2')}
                >
                  <ColorTag color={c}>{form.value.label || c}</ColorTag>
                </button>
              ))}
            </div>
          </Field>
          <div className="grid grid-cols-[6rem_1fr] items-end gap-4">
            <Field label={t.dicts.sort} htmlFor="i-sort">
              <Input id="i-sort" type="number" value={form.value.sort} onChange={(e) => form.set('sort', Number(e.target.value))} />
            </Field>
            <Label className="h-9 font-normal">
              <Switch checked={form.value.enabled} onCheckedChange={(on) => form.set('enabled', on)} />
              {t.common.enabled}
            </Label>
          </div>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
          <Button type="submit" form="item-form" disabled={save.isPending}>{t.common.save}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function Items({ dict }: { dict: Dict }) {
  const t = useT()
  const can = usePermission()
  const queryClient = useQueryClient()
  const [editing, setEditing] = useState<{ item: Item | null } | null>(null)
  const query = useQuery({ queryKey: ['dict-items', dict.id], queryFn: () => api.get<Item[]>(`/dicts/${dict.id}/items`) })
  const remove = useMutation({
    mutationFn: (id: number) => api.del(`/dict-items/${id}`),
    onSuccess: () => {
      toast.success(t.common.deleted)
      queryClient.invalidateQueries({ queryKey: ['dict-items', dict.id] })
      queryClient.invalidateQueries({ queryKey: ['dicts'] })
      queryClient.invalidateQueries({ queryKey: ['dict-options'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const columns: Column<Item>[] = [
    { id: 'label', header: t.dicts.label, fixed: true, cell: (i) => <ColorTag color={i.color}>{i.label}</ColorTag> },
    { id: 'value', header: t.dicts.value, cell: (i) => <code className="font-mono text-xs">{i.value}</code> },
    { id: 'sort', header: t.dicts.sort, className: 'w-16', cell: (i) => <span className="tabular-nums">{i.sort}</span> },
    { id: 'enabled', header: t.users.status, cell: (i) => (i.enabled ? <Badge variant="secondary">{t.common.enabled}</Badge> : <Badge variant="outline">{t.common.disabled}</Badge>) },
    {
      id: 'actions',
      header: t.common.actions,
      fixed: true,
      className: 'w-24 text-right',
      cell: (i) => (
        <div className="flex justify-end">
          {can('system:dict:edit') && (
            <Button variant="ghost" size="icon-sm" aria-label={t.common.edit} title={t.common.edit} onClick={() => setEditing({ item: i })}><Pencil /></Button>
          )}
          {can('system:dict:delete') && (
            <ConfirmButton title={fmt(t.dicts.deleteItemConfirm, { name: i.label })} onConfirm={() => remove.mutate(i.id)} />
          )}
        </div>
      ),
    },
  ]
  return (
    <Card className="min-w-0">
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          {dict.name} <code className="rounded bg-muted px-1.5 py-0.5 font-mono text-xs font-normal">{dict.code}</code>
        </CardTitle>
        <CardDescription>
          {t.dicts.usage}: <code className="font-mono text-xs">{`useDict('${dict.code}')`}</code> · <code className="font-mono text-xs">{`<DictTag code="${dict.code}" value={…} />`}</code>
        </CardDescription>
      </CardHeader>
      <CardContent>
        <DataTable
          id="dict-items"
          columns={columns}
          rows={query.data}
          rowKey={(i) => i.id}
          loading={query.isFetching}
          onRefresh={() => query.refetch()}
          actions={can('system:dict:create') && <Button size="sm" onClick={() => setEditing({ item: null })}><Plus /> {t.dicts.newItem}</Button>}
        />
      </CardContent>
      {editing && <ItemDialog dictId={dict.id} item={editing.item} onClose={() => setEditing(null)} />}
    </Card>
  )
}

export default function DictsPage() {
  const t = useT()
  const can = usePermission()
  const queryClient = useQueryClient()
  const [keyword, setKeyword] = useState('')
  const [selectedId, setSelectedId] = useState<number | null>(null)
  const [editing, setEditing] = useState<{ dict: Dict | null } | null>(null)
  const query = useQuery({ queryKey: ['dicts', keyword], queryFn: () => api.get<Dict[]>('/dicts', { keyword }) })
  const dicts = query.data ?? []
  const selected = dicts.find((d) => d.id === selectedId) ?? dicts[0]
  const remove = useMutation({
    mutationFn: (id: number) => api.del(`/dicts/${id}`),
    onSuccess: () => {
      toast.success(t.common.deleted)
      queryClient.invalidateQueries({ queryKey: ['dicts'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })

  return (
    <>
      <PageHeader title={t.dicts.title} description={t.dicts.description} />
      <div className="grid items-start gap-6 lg:grid-cols-[20rem_1fr]">
        <Card className="gap-3">
          <CardHeader>
            <CardTitle>{t.dicts.title}</CardTitle>
            {can('system:dict:create') && (
              <CardAction>
                <Button size="sm" onClick={() => setEditing({ dict: null })}><Plus /> {t.common.create}</Button>
              </CardAction>
            )}
          </CardHeader>
          <CardContent className="grid gap-2">
            <SearchInput value={keyword} onChange={setKeyword} placeholder={t.common.search} className="sm:w-full" />
            <div className="grid gap-1">
              {dicts.map((d) => (
                <div
                  key={d.id}
                  role="button"
                  tabIndex={0}
                  onClick={() => setSelectedId(d.id)}
                  onKeyDown={(e) => e.key === 'Enter' && setSelectedId(d.id)}
                  className={cn(
                    'reveal group flex cursor-pointer items-center gap-3 rounded-md border border-transparent px-3 py-2 text-sm transition hover:bg-muted/60',
                    selected?.id === d.id && 'border-primary/30 bg-primary/5',
                  )}
                >
                  <BookA className={cn('size-4 shrink-0 text-muted-foreground', selected?.id === d.id && 'text-primary')} />
                  <div className="grid min-w-0 flex-1 leading-tight">
                    <span className={cn('truncate font-medium', !d.enabled && 'text-muted-foreground line-through')}>{d.name}</span>
                    <span className="truncate font-mono text-xs text-muted-foreground">{d.code} · {fmt(t.dicts.itemCount, { count: d.item_count })}</span>
                  </div>
                  <div className="flex opacity-0 transition group-hover:opacity-100" onClick={(e) => e.stopPropagation()}>
                    {can('system:dict:edit') && (
                      <Button variant="ghost" size="icon-xs" aria-label={t.common.edit} onClick={() => setEditing({ dict: d })}><Pencil /></Button>
                    )}
                    {can('system:dict:delete') && (
                      <ConfirmButton title={fmt(t.dicts.deleteConfirm, { name: d.name })} description={t.common.cannotUndo} onConfirm={() => remove.mutate(d.id)} />
                    )}
                  </div>
                </div>
              ))}
              {!query.isLoading && dicts.length === 0 && <p className="py-6 text-center text-sm text-muted-foreground">{t.common.noData}</p>}
            </div>
          </CardContent>
        </Card>
        {selected ? <Items key={selected.id} dict={selected} /> : <Card><CardContent className="py-16 text-center text-sm text-muted-foreground">{t.dicts.pick}</CardContent></Card>}
      </div>
      {editing && <DictDialog dict={editing.dict} onClose={() => setEditing(null)} onSaved={setSelectedId} />}
    </>
  )
}
