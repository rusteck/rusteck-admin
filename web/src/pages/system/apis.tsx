import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Pencil, Plus, RefreshCw, Trash2 } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { ConfirmButton, Field, MethodBadge, PageHeader, useForm } from '@/components/common'
import { type Column, DataTable, usePaging } from '@/components/data-table'
import { FilterSelect } from '@/components/filter-select'
import { SearchInput } from '@/components/search-input'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { usePermission } from '@/lib/permission'
import { errorMessage } from '@/lib/queries'
import type { Api, Page } from '@/lib/types'

const METHODS = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE']

function ApiDialog({ item, onClose }: { item: Api | null; onClose: () => void }) {
  const t = useT()
  const queryClient = useQueryClient()
  const form = useForm({
    path: item?.path ?? '/api/',
    method: item?.method ?? 'GET',
    api_group: item?.api_group ?? '',
    description: item?.description ?? '',
  })
  const save = useMutation({
    mutationFn: () => (item ? api.put(`/apis/${item.id}`, form.value) : api.post('/apis', form.value)),
    onSuccess: () => {
      toast.success(item ? t.common.updated : t.common.created_ok)
      queryClient.invalidateQueries({ queryKey: ['apis'] })
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{item ? t.apiAdmin.edit : t.apiAdmin.new}</DialogTitle>
        </DialogHeader>
        <form id="api-form" className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
          <div className="grid grid-cols-[8rem_1fr] gap-4">
            <Field label={t.apiAdmin.method}>
              <Select value={form.value.method} onValueChange={(v) => form.set('method', v ?? 'GET')}>
                <SelectTrigger className="w-full"><SelectValue /></SelectTrigger>
                <SelectContent>
                  {METHODS.map((m) => <SelectItem key={m} value={m}>{m}</SelectItem>)}
                </SelectContent>
              </Select>
            </Field>
            <Field label={t.apiAdmin.pathLabel} htmlFor="a-path">
              <Input id="a-path" className="font-mono" placeholder="/api/users/{id}" value={form.value.path} onChange={(e) => form.set('path', e.target.value)} required />
            </Field>
          </div>
          <div className="grid grid-cols-2 gap-4">
            <Field label={t.apiAdmin.group} htmlFor="a-group">
              <Input id="a-group" value={form.value.api_group} onChange={(e) => form.set('api_group', e.target.value)} />
            </Field>
            <Field label={t.apiAdmin.descriptionLabel} htmlFor="a-desc">
              <Input id="a-desc" value={form.value.description} onChange={(e) => form.set('description', e.target.value)} />
            </Field>
          </div>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
          <Button type="submit" form="api-form" disabled={save.isPending}>{t.common.save}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default function ApisPage() {
  const t = useT()
  const queryClient = useQueryClient()
  const can = usePermission()
  const paging = usePaging(20)
  const [filters, setFilters] = useState({ keyword: '', method: '', api_group: '' })
  const [selected, setSelected] = useState<Set<number | string>>(new Set())
  const [editing, setEditing] = useState<{ item: Api | null } | null>(null)

  const { data: groups = [] } = useQuery({ queryKey: ['apis', 'groups'], queryFn: () => api.get<string[]>('/apis/groups') })
  const query = useQuery({
    queryKey: ['apis', paging.page, paging.pageSize, filters],
    queryFn: () => api.get<Page<Api>>('/apis', { page: paging.page, page_size: paging.pageSize, ...filters }),
    placeholderData: keepPreviousData,
  })
  const filter = (patch: Partial<typeof filters>) => {
    paging.reset()
    setSelected(new Set())
    setFilters((f) => ({ ...f, ...patch }))
  }
  const sync = useMutation({
    mutationFn: () => api.post<{ added: number; total: number }>('/apis/sync'),
    onSuccess: (r) => {
      toast.success(fmt(t.apiAdmin.synced, r))
      queryClient.invalidateQueries({ queryKey: ['apis'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const remove = useMutation({
    mutationFn: (ids: number[]) => api.del('/apis', { ids }),
    onSuccess: () => {
      toast.success(t.common.deleted)
      setSelected(new Set())
      queryClient.invalidateQueries({ queryKey: ['apis'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })

  const columns: Column<Api>[] = [
    { id: 'method', header: t.apiAdmin.method, className: 'w-24', cell: (a) => <MethodBadge method={a.method} /> },
    { id: 'path', header: t.apiAdmin.path, fixed: true, cell: (a) => <code className="font-mono text-xs">{a.path}</code> },
    { id: 'group', header: t.apiAdmin.group, cell: (a) => a.api_group },
    { id: 'description', header: t.apiAdmin.descriptionLabel, cell: (a) => <span className="text-muted-foreground">{a.description}</span> },
    {
      id: 'actions',
      header: t.common.actions,
      fixed: true,
      className: 'w-24 text-right',
      cell: (a) => (
        <div className="flex justify-end">
          {can('system:api:edit') && (
            <Button variant="ghost" size="icon-sm" aria-label={t.common.edit} title={t.common.edit} onClick={() => setEditing({ item: a })}>
              <Pencil />
            </Button>
          )}
          {can('system:api:delete') && (
            <ConfirmButton title={fmt(t.apiAdmin.deleteConfirm, { name: `${a.method} ${a.path}` })} description={t.apiAdmin.deleteHint} onConfirm={() => remove.mutate([a.id])} />
          )}
        </div>
      ),
    },
  ]

  return (
    <>
      <PageHeader title={t.apiAdmin.title} description={t.apiAdmin.description} />
      <Card>
        <CardContent>
          <DataTable
            id="apis"
            columns={columns}
            rows={query.data?.list}
            rowKey={(a) => a.id}
            loading={query.isFetching}
            onRefresh={() => query.refetch()}
            pagination={paging.props(query.data?.total ?? 0)}
            selection={can('system:api:delete') ? { selected, onChange: setSelected } : undefined}
            filters={
              <>
                <SearchInput value={filters.keyword} onChange={(keyword) => filter({ keyword })} placeholder={t.apiAdmin.searchPlaceholder} />
                <FilterSelect value={filters.method} onChange={(method) => filter({ method })} allLabel={t.apiAdmin.allMethods} className="w-32" options={METHODS.map((m) => ({ value: m, label: m }))} />
                <FilterSelect value={filters.api_group} onChange={(api_group) => filter({ api_group })} allLabel={t.apiAdmin.allGroups} className="w-40" options={groups.map((g) => ({ value: g, label: g }))} />
              </>
            }
            actions={
              <>
                {can('system:api:sync') && (
                  <Button variant="outline" size="sm" onClick={() => sync.mutate()} disabled={sync.isPending}>
                    <RefreshCw className={sync.isPending ? 'animate-spin' : ''} /> {t.apiAdmin.sync}
                  </Button>
                )}
                {can('system:api:create') && (
                  <Button size="sm" onClick={() => setEditing({ item: null })}>
                    <Plus /> {t.apiAdmin.new}
                  </Button>
                )}
              </>
            }
            batchActions={
              <ConfirmButton
                title={fmt(t.common.batchDeleteConfirm, { count: selected.size })}
                description={t.apiAdmin.deleteHint}
                onConfirm={() => remove.mutate([...selected] as number[])}
                trigger={<Button variant="ghost" size="sm" className="text-destructive"><Trash2 /> {t.common.batchDelete}</Button>}
              />
            }
          />
        </CardContent>
      </Card>
      {editing && <ApiDialog item={editing.item} onClose={() => setEditing(null)} />}
    </>
  )
}
