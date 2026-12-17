import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { ChevronRight, Pencil, Plus } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { ConfirmButton, Field, PageHeader, useForm } from '@/components/common'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { usePermission } from '@/lib/permission'
import { errorMessage } from '@/lib/queries'
import { cn } from '@/lib/utils'

interface Department {
  id: number
  parent_id: number | null
  name: string
  sort: number
  enabled: boolean
  tenant_id: number
}

interface DepartmentNode extends Department {
  children?: DepartmentNode[]
}

interface DepartmentList {
  list: Department[]
  tree: DepartmentNode[]
}

interface DeptForm {
  name: string
  parent_id: string
  sort: number
  enabled: boolean
}

function visibleRows(nodes: DepartmentNode[], expanded: Set<number>, depth = 0): { node: DepartmentNode; depth: number }[] {
  return nodes.flatMap((n) => [
    { node: n, depth },
    ...(expanded.has(n.id) ? visibleRows(n.children ?? [], expanded, depth + 1) : []),
  ])
}

function DeptDialog({
  dept,
  parentId,
  list,
  onClose,
}: {
  dept: Department | null
  parentId: number | null
  list: Department[]
  onClose: () => void
}) {
  const t = useT()
  const queryClient = useQueryClient()
  const form = useForm<DeptForm>({
    name: dept?.name ?? '',
    parent_id: String(dept?.parent_id ?? parentId ?? ''),
    sort: dept?.sort ?? 0,
    enabled: dept?.enabled ?? true,
  })
  const parents = [
    { value: '', label: t.departments.topLevel },
    ...list
      .filter((d) => d.id !== dept?.id)
      .map((d) => ({ value: String(d.id), label: d.name })),
  ]
  const body = {
    name: form.value.name,
    parent_id: form.value.parent_id ? Number(form.value.parent_id) : null,
    sort: form.value.sort,
    enabled: form.value.enabled,
  }
  const save = useMutation({
    mutationFn: () => (dept ? api.put(`/departments/${dept.id}`, body) : api.post<number>('/departments', body)),
    onSuccess: () => {
      toast.success(dept ? t.common.updated : t.common.created_ok)
      queryClient.invalidateQueries({ queryKey: ['departments'] })
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent>
        <DialogHeader><DialogTitle>{dept ? fmt(t.departments.edit, { name: dept.name }) : t.departments.new}</DialogTitle></DialogHeader>
        <form id="dept-form" className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
          <Field label={t.departments.name} htmlFor="d-name">
            <Input id="d-name" value={form.value.name} onChange={(e) => form.set('name', e.target.value)} required />
          </Field>
          <Field label={t.departments.parent}>
            <Select items={parents} value={form.value.parent_id} onValueChange={(v) => form.set('parent_id', v)}>
              <SelectTrigger className="w-full"><SelectValue placeholder={t.departments.topLevel} /></SelectTrigger>
              <SelectContent>
                <SelectItem value="">{t.departments.topLevel}</SelectItem>
                {parents.filter((p) => p.value).map((p) => <SelectItem key={p.value} value={p.value}>{p.label}</SelectItem>)}
              </SelectContent>
            </Select>
          </Field>
          <div className="grid grid-cols-[6rem_1fr] items-end gap-4">
            <Field label={t.departments.sort} htmlFor="d-sort">
              <Input id="d-sort" type="number" value={form.value.sort} onChange={(e) => form.set('sort', Number(e.target.value))} />
            </Field>
            <Label className="h-9 font-normal">
              <Switch checked={form.value.enabled} onCheckedChange={(on) => form.set('enabled', on)} />
              {t.common.enabled}
            </Label>
          </div>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
          <Button type="submit" form="dept-form" disabled={save.isPending}>{t.common.save}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default function DepartmentsPage() {
  const t = useT()
  const can = usePermission()
  const queryClient = useQueryClient()
  const [expanded, setExpanded] = useState<Set<number>>(() => new Set())
  const [editing, setEditing] = useState<{ dept: Department | null; parentId: number | null } | null>(null)
  const query = useQuery({
    queryKey: ['departments'],
    queryFn: () => api.get<DepartmentList>('/departments'),
  })
  const list = query.data?.list ?? []
  const rows = visibleRows(query.data?.tree ?? [], expanded)
  const remove = useMutation({
    mutationFn: (id: number) => api.del(`/departments/${id}`),
    onSuccess: () => {
      toast.success(t.common.deleted)
      queryClient.invalidateQueries({ queryKey: ['departments'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const toggle = (id: number) =>
    setExpanded((s) => {
      const next = new Set(s)
      if (next.has(id)) next.delete(id)
      else next.add(id)
      return next
    })

  return (
    <div className="grid gap-4">
      <PageHeader title={t.departments.title} description={t.departments.description}>
        {can('system:department:create') && (
          <Button onClick={() => setEditing({ dept: null, parentId: null })}>
            <Plus /> {t.common.create}
          </Button>
        )}
      </PageHeader>
      <Card>
        <CardContent className="p-0">
          <Table id="departments">
            <TableHeader>
              <TableRow>
                <TableHead>{t.departments.name}</TableHead>
                <TableHead className="w-20">{t.departments.sort}</TableHead>
                <TableHead>{t.users.status}</TableHead>
                <TableHead className="w-28 text-right">{t.common.actions}</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {rows.map(({ node, depth }) => {
                const hasChildren = (node.children?.length ?? 0) > 0
                const open = expanded.has(node.id)
                return (
                  <TableRow key={node.id}>
                    <TableCell>
                      <div className="flex items-center gap-1" style={{ paddingLeft: depth * 16 }}>
                        {hasChildren ? (
                          <button type="button" className="rounded p-0.5 hover:bg-muted" onClick={() => toggle(node.id)} aria-expanded={open}>
                            <ChevronRight className={cn('size-4 transition', open && 'rotate-90')} />
                          </button>
                        ) : (
                          <span className="size-5" />
                        )}
                        <span className="font-medium">{node.name}</span>
                      </div>
                    </TableCell>
                    <TableCell className="tabular-nums">{node.sort}</TableCell>
                    <TableCell>
                      {node.enabled ? <Badge variant="secondary">{t.common.enabled}</Badge> : <Badge variant="outline">{t.common.disabled}</Badge>}
                    </TableCell>
                    <TableCell className="text-right">
                      <div className="flex justify-end gap-1">
                        {can('system:department:create') && (
                          <Button variant="ghost" size="icon" title={t.departments.addChild} onClick={() => setEditing({ dept: null, parentId: node.id })}>
                            <Plus className="size-4" />
                          </Button>
                        )}
                        {can('system:department:edit') && (
                          <Button variant="ghost" size="icon" onClick={() => setEditing({ dept: node, parentId: null })}>
                            <Pencil className="size-4" />
                          </Button>
                        )}
                        {can('system:department:delete') && (
                          <ConfirmButton
                            variant="ghost"
                            size="icon"
                            title={t.common.delete}
                            message={fmt(t.departments.deleteConfirm, { name: node.name })}
                            onConfirm={() => remove.mutate(node.id)}
                          />
                        )}
                      </div>
                    </TableCell>
                  </TableRow>
                )
              })}
              {!query.isLoading && rows.length === 0 && (
                <TableRow><TableCell colSpan={4} className="text-center text-muted-foreground">{t.common.noData}</TableCell></TableRow>
              )}
            </TableBody>
          </Table>
        </CardContent>
      </Card>
      {editing && <DeptDialog dept={editing.dept} parentId={editing.parentId} list={list} onClose={() => setEditing(null)} />}
    </div>
  )
}