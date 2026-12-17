import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Pencil, Plus } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { ConfirmButton, Field, PageHeader, useForm } from '@/components/common'
import { type Column, DataTable } from '@/components/data-table'
import { SearchInput } from '@/components/search-input'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Switch } from '@/components/ui/switch'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { usePermission } from '@/lib/permission'
import { errorMessage } from '@/lib/queries'

interface Position {
  id: number
  name: string
  code: string
  sort: number
  enabled: boolean
}

function PositionDialog({ position, onClose }: { position: Position | null; onClose: () => void }) {
  const t = useT()
  const queryClient = useQueryClient()
  const form = useForm({
    name: position?.name ?? '',
    code: position?.code ?? '',
    sort: position?.sort ?? 0,
    enabled: position?.enabled ?? true,
  })
  const save = useMutation({
    mutationFn: () => (position ? api.put(`/positions/${position.id}`, form.value) : api.post<number>('/positions', form.value)),
    onSuccess: () => {
      toast.success(position ? t.common.updated : t.common.created_ok)
      queryClient.invalidateQueries({ queryKey: ['positions'] })
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent>
        <DialogHeader><DialogTitle>{position ? fmt(t.positions.edit, { name: position.name }) : t.positions.new}</DialogTitle></DialogHeader>
        <form id="pos-form" className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
          <div className="grid grid-cols-2 gap-4">
            <Field label={t.positions.name} htmlFor="p-name">
              <Input id="p-name" value={form.value.name} onChange={(e) => form.set('name', e.target.value)} required />
            </Field>
            <Field label={t.positions.code} htmlFor="p-code">
              <Input id="p-code" className="font-mono" value={form.value.code} onChange={(e) => form.set('code', e.target.value)} required />
            </Field>
          </div>
          <div className="grid grid-cols-[6rem_1fr] items-end gap-4">
            <Field label={t.positions.sort} htmlFor="p-sort">
              <Input id="p-sort" type="number" value={form.value.sort} onChange={(e) => form.set('sort', Number(e.target.value))} />
            </Field>
            <Label className="h-9 font-normal">
              <Switch checked={form.value.enabled} onCheckedChange={(on) => form.set('enabled', on)} />
              {t.common.enabled}
            </Label>
          </div>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
          <Button type="submit" form="pos-form" disabled={save.isPending}>{t.common.save}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default function PositionsPage() {
  const t = useT()
  const can = usePermission()
  const queryClient = useQueryClient()
  const [keyword, setKeyword] = useState('')
  const [editing, setEditing] = useState<{ position: Position | null } | null>(null)
  const query = useQuery({ queryKey: ['positions'], queryFn: () => api.get<Position[]>('/positions') })
  const rows = (query.data ?? []).filter((p) => !keyword || `${p.name} ${p.code}`.toLowerCase().includes(keyword.toLowerCase()))
  const remove = useMutation({
    mutationFn: (id: number) => api.del(`/positions/${id}`),
    onSuccess: () => {
      toast.success(t.common.deleted)
      queryClient.invalidateQueries({ queryKey: ['positions'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const columns: Column<Position>[] = [
    { id: 'name', header: t.positions.name, fixed: true, cell: (p) => p.name },
    { id: 'code', header: t.positions.code, cell: (p) => <code className="font-mono text-xs">{p.code}</code> },
    { id: 'sort', header: t.positions.sort, className: 'w-16', cell: (p) => <span className="tabular-nums">{p.sort}</span> },
    { id: 'enabled', header: t.users.status, cell: (p) => (p.enabled ? <Badge variant="secondary">{t.common.enabled}</Badge> : <Badge variant="outline">{t.common.disabled}</Badge>) },
    {
      id: 'actions',
      header: t.common.actions,
      fixed: true,
      className: 'w-24 text-right',
      cell: (p) => (
        <div className="flex justify-end gap-1">
          {can('system:position:edit') && (
            <Button variant="ghost" size="icon" onClick={() => setEditing({ position: p })}><Pencil className="size-4" /></Button>
          )}
          {can('system:position:delete') && (
            <ConfirmButton
              title={fmt(t.positions.deleteConfirm, { name: p.name })}
              description={t.common.cannotUndo}
              onConfirm={() => remove.mutate(p.id)}
            />
          )}
        </div>
      ),
    },
  ]
  return (
    <div className="grid gap-4">
      <PageHeader title={t.positions.title} description={t.positions.description}>
        {can('system:position:create') && (
          <Button onClick={() => setEditing({ position: null })}><Plus /> {t.common.create}</Button>
        )}
      </PageHeader>
      <Card>
        <CardContent className="grid gap-4 pt-6">
          <SearchInput value={keyword} onChange={setKeyword} placeholder={t.positions.searchPlaceholder} className="max-w-sm" />
          <DataTable id="positions" columns={columns} rows={rows} rowKey={(p) => p.id} loading={query.isLoading} />
        </CardContent>
      </Card>
      {editing && <PositionDialog position={editing.position} onClose={() => setEditing(null)} />}
    </div>
  )
}