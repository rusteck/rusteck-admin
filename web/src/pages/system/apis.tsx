import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Pencil, Plus, RefreshCw, Search } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { ConfirmButton, EmptyRow, Field, MethodBadge, PageHeader, Pager, useForm } from '@/components/common'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { api } from '@/lib/api'
import { errorMessage } from '@/lib/queries'
import type { Api, Page } from '@/lib/types'

const PAGE_SIZE = 15
const METHODS = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE']
const ANY = '__any__'

function ApiDialog({ item, onClose }: { item: Api | null; onClose: () => void }) {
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
      toast.success(item ? 'API updated' : 'API created')
      queryClient.invalidateQueries({ queryKey: ['apis'] })
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{item ? 'Edit API' : 'New API'}</DialogTitle>
        </DialogHeader>
        <form id="api-form" className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
          <div className="grid grid-cols-[8rem_1fr] gap-4">
            <Field label="Method">
              <Select value={form.value.method} onValueChange={(v) => form.set('method', v ?? 'GET')}>
                <SelectTrigger className="w-full"><SelectValue /></SelectTrigger>
                <SelectContent>
                  {METHODS.map((m) => <SelectItem key={m} value={m}>{m}</SelectItem>)}
                </SelectContent>
              </Select>
            </Field>
            <Field label="Path (route template)" htmlFor="a-path">
              <Input id="a-path" className="font-mono" placeholder="/api/users/{id}" value={form.value.path} onChange={(e) => form.set('path', e.target.value)} required />
            </Field>
          </div>
          <div className="grid grid-cols-2 gap-4">
            <Field label="Group" htmlFor="a-group">
              <Input id="a-group" value={form.value.api_group} onChange={(e) => form.set('api_group', e.target.value)} />
            </Field>
            <Field label="Description" htmlFor="a-desc">
              <Input id="a-desc" value={form.value.description} onChange={(e) => form.set('description', e.target.value)} />
            </Field>
          </div>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>Cancel</Button>
          <Button type="submit" form="api-form" disabled={save.isPending}>Save</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default function ApisPage() {
  const queryClient = useQueryClient()
  const [page, setPage] = useState(1)
  const [keyword, setKeyword] = useState('')
  const [filters, setFilters] = useState({ keyword: '', method: '', api_group: '' })
  const [editing, setEditing] = useState<{ item: Api | null } | null>(null)

  const { data: groups = [] } = useQuery({ queryKey: ['apis', 'groups'], queryFn: () => api.get<string[]>('/apis/groups') })
  const { data, isLoading } = useQuery({
    queryKey: ['apis', page, filters],
    queryFn: () => api.get<Page<Api>>('/apis', { page, page_size: PAGE_SIZE, ...filters }),
    placeholderData: keepPreviousData,
  })
  const applyFilter = (patch: Partial<typeof filters>) => {
    setPage(1)
    setFilters((f) => ({ ...f, ...patch }))
  }
  const sync = useMutation({
    mutationFn: () => api.post<{ added: number; total: number }>('/apis/sync'),
    onSuccess: (r) => {
      toast.success(`Synced ${r.total} routes, ${r.added} new`)
      queryClient.invalidateQueries({ queryKey: ['apis'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const remove = useMutation({
    mutationFn: (id: number) => api.del(`/apis/${id}`),
    onSuccess: () => {
      toast.success('API deleted')
      queryClient.invalidateQueries({ queryKey: ['apis'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const groupItems = [{ value: ANY, label: 'All groups' }, ...groups.map((g) => ({ value: g, label: g }))]
  const methodItems = [{ value: ANY, label: 'All methods' }, ...METHODS.map((m) => ({ value: m, label: m }))]

  return (
    <>
      <PageHeader title="APIs" description="Routes behind the permission check. Sync picks up new handlers from the server.">
        <Button variant="outline" onClick={() => sync.mutate()} disabled={sync.isPending}>
          <RefreshCw className={sync.isPending ? 'animate-spin' : ''} /> Sync
        </Button>
        <Button onClick={() => setEditing({ item: null })}>
          <Plus /> New API
        </Button>
      </PageHeader>
      <Card>
        <CardContent>
          <div className="mb-3 flex flex-wrap gap-2">
            <form className="relative" onSubmit={(e) => { e.preventDefault(); applyFilter({ keyword }) }}>
              <Search className="absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
              <Input className="w-64 pl-8" placeholder="Search path or description" value={keyword} onChange={(e) => setKeyword(e.target.value)} />
            </form>
            <Select items={methodItems} value={filters.method || ANY} onValueChange={(v) => applyFilter({ method: v === ANY || !v ? '' : v })}>
              <SelectTrigger className="w-36"><SelectValue /></SelectTrigger>
              <SelectContent>
                {methodItems.map((m) => <SelectItem key={m.value} value={m.value}>{m.label}</SelectItem>)}
              </SelectContent>
            </Select>
            <Select items={groupItems} value={filters.api_group || ANY} onValueChange={(v) => applyFilter({ api_group: v === ANY || !v ? '' : v })}>
              <SelectTrigger className="w-44"><SelectValue /></SelectTrigger>
              <SelectContent>
                {groupItems.map((g) => <SelectItem key={g.value} value={g.value}>{g.label}</SelectItem>)}
              </SelectContent>
            </Select>
          </div>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead className="w-24">Method</TableHead>
                <TableHead>Path</TableHead>
                <TableHead>Group</TableHead>
                <TableHead>Description</TableHead>
                <TableHead className="w-24 text-right">Actions</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {!data?.list.length && <EmptyRow cols={5} loading={isLoading} />}
              {data?.list.map((a) => (
                <TableRow key={a.id}>
                  <TableCell><MethodBadge method={a.method} /></TableCell>
                  <TableCell><code className="font-mono text-xs">{a.path}</code></TableCell>
                  <TableCell>{a.api_group}</TableCell>
                  <TableCell className="text-muted-foreground">{a.description}</TableCell>
                  <TableCell className="text-right">
                    <Button variant="ghost" size="icon-sm" aria-label="Edit" onClick={() => setEditing({ item: a })}>
                      <Pencil />
                    </Button>
                    <ConfirmButton title={`Delete ${a.method} ${a.path}?`} description="Roles lose this grant. Sync adds it back if the route still exists." onConfirm={() => remove.mutate(a.id)} />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
          {data && <Pager page={page} pageSize={PAGE_SIZE} total={data.total} onChange={setPage} />}
        </CardContent>
      </Card>
      {editing && <ApiDialog item={editing.item} onClose={() => setEditing(null)} />}
    </>
  )
}
