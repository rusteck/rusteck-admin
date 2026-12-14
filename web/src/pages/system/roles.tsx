import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { KeySquare, Pencil, Plus } from 'lucide-react'
import { useMemo, useState } from 'react'
import { toast } from 'sonner'
import { ConfirmButton, EmptyRow, Field, MethodBadge, PageHeader, useForm } from '@/components/common'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Checkbox } from '@/components/ui/checkbox'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { Textarea } from '@/components/ui/textarea'
import { api } from '@/lib/api'
import { errorMessage, flattenMenus, formatTime } from '@/lib/queries'
import type { Api, MenuNode, Page, Role } from '@/lib/types'

function RoleDialog({ role, onClose }: { role: Role | null; onClose: () => void }) {
  const queryClient = useQueryClient()
  const form = useForm({ name: role?.name ?? '', code: role?.code ?? '', description: role?.description ?? '' })
  const save = useMutation({
    mutationFn: () => (role ? api.put(`/roles/${role.id}`, form.value) : api.post('/roles', form.value)),
    onSuccess: () => {
      toast.success(role ? 'Role updated' : 'Role created')
      queryClient.invalidateQueries({ queryKey: ['roles'] })
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{role ? `Edit ${role.name}` : 'New role'}</DialogTitle>
        </DialogHeader>
        <form id="role-form" className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
          <div className="grid grid-cols-2 gap-4">
            <Field label="Name" htmlFor="r-name">
              <Input id="r-name" value={form.value.name} onChange={(e) => form.set('name', e.target.value)} required />
            </Field>
            <Field label="Code" htmlFor="r-code">
              <Input id="r-code" className="font-mono" value={form.value.code} disabled={role?.code === 'admin'} onChange={(e) => form.set('code', e.target.value)} required />
            </Field>
          </div>
          <Field label="Description" htmlFor="r-desc">
            <Textarea id="r-desc" value={form.value.description} onChange={(e) => form.set('description', e.target.value)} />
          </Field>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>Cancel</Button>
          <Button type="submit" form="role-form" disabled={save.isPending}>Save</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

/** Toggles ids in a set; a menu toggles its whole subtree. */
function MenuTree({ nodes, checked, onToggle, depth = 0 }: { nodes: MenuNode[]; checked: Set<number>; onToggle: (node: MenuNode, on: boolean) => void; depth?: number }) {
  return nodes.map((n) => (
    <div key={n.id}>
      <Label className="py-1 font-normal" style={{ paddingLeft: depth * 20 }}>
        <Checkbox checked={checked.has(n.id)} onCheckedChange={(on) => onToggle(n, on)} />
        {n.title}
        <span className="font-mono text-xs text-muted-foreground">{n.path}</span>
        {n.hidden && <Badge variant="outline">hidden</Badge>}
      </Label>
      <MenuTree nodes={n.children} checked={checked} onToggle={onToggle} depth={depth + 1} />
    </div>
  ))
}

function PermissionDialog({ role, onClose }: { role: Role; onClose: () => void }) {
  const granted = useQuery({
    queryKey: ['role-perms', role.id],
    queryFn: async () => ({
      menus: await api.get<number[]>(`/roles/${role.id}/menus`),
      apis: await api.get<number[]>(`/roles/${role.id}/apis`),
    }),
    gcTime: 0,
  })
  if (!granted.data) return null
  return <PermissionEditor role={role} granted={granted.data} onClose={onClose} />
}

function PermissionEditor({ role, granted, onClose }: { role: Role; granted: { menus: number[]; apis: number[] }; onClose: () => void }) {
  const { data: menus = [] } = useQuery({ queryKey: ['menus'], queryFn: () => api.get<MenuNode[]>('/menus') })
  const { data: apis } = useQuery({ queryKey: ['apis', 'all'], queryFn: () => api.get<Page<Api>>('/apis', { page_size: 500 }) })
  const [menuIds, setMenuIds] = useState(() => new Set(granted.menus))
  const [apiIds, setApiIds] = useState(() => new Set(granted.apis))

  const groups = useMemo(() => {
    const map = new Map<string, Api[]>()
    for (const a of apis?.list ?? []) map.set(a.api_group, [...(map.get(a.api_group) ?? []), a])
    return [...map.entries()]
  }, [apis])

  const toggle = (set: Set<number>, ids: number[], on: boolean) => {
    const next = new Set(set)
    for (const id of ids) {
      if (on) next.add(id)
      else next.delete(id)
    }
    return next
  }

  const save = useMutation({
    mutationFn: async () => {
      await api.put(`/roles/${role.id}/menus`, { ids: [...menuIds] })
      await api.put(`/roles/${role.id}/apis`, { ids: [...apiIds] })
    },
    onSuccess: () => {
      toast.success('Permissions saved')
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const isAdmin = role.code === 'admin'

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>Permissions · {role.name}</DialogTitle>
          {isAdmin && <DialogDescription>The admin role can call every API regardless of these settings, and sees every menu.</DialogDescription>}
        </DialogHeader>
        <Tabs defaultValue="menus">
          <TabsList>
            <TabsTrigger value="menus">Menus ({menuIds.size})</TabsTrigger>
            <TabsTrigger value="apis">APIs ({apiIds.size})</TabsTrigger>
          </TabsList>
          <TabsContent value="menus" className="max-h-[55vh] overflow-y-auto rounded-md border p-3">
            <MenuTree
              nodes={menus}
              checked={menuIds}
              onToggle={(node, on) => setMenuIds((s) => toggle(s, flattenMenus([node]).map((m) => m.id), on))}
            />
          </TabsContent>
          <TabsContent value="apis" className="max-h-[55vh] space-y-4 overflow-y-auto rounded-md border p-3">
            {groups.map(([group, items]) => {
              const ids = items.map((a) => a.id)
              const all = ids.every((id) => apiIds.has(id))
              return (
                <div key={group}>
                  <Label className="mb-1 font-semibold">
                    <Checkbox checked={all} onCheckedChange={(on) => setApiIds((s) => toggle(s, ids, on))} />
                    {group || 'ungrouped'}
                  </Label>
                  <div className="grid gap-1 pl-6">
                    {items.map((a) => (
                      <Label key={a.id} className="font-normal">
                        <Checkbox checked={apiIds.has(a.id)} onCheckedChange={(on) => setApiIds((s) => toggle(s, [a.id], on))} />
                        <MethodBadge method={a.method} />
                        <span className="font-mono text-xs">{a.path}</span>
                        <span className="text-muted-foreground">{a.description}</span>
                      </Label>
                    ))}
                  </div>
                </div>
              )
            })}
          </TabsContent>
        </Tabs>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>Cancel</Button>
          <Button onClick={() => save.mutate()} disabled={save.isPending}>Save</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default function RolesPage() {
  const queryClient = useQueryClient()
  const { data: roles, isLoading } = useQuery({ queryKey: ['roles'], queryFn: () => api.get<Role[]>('/roles') })
  const [editing, setEditing] = useState<{ role: Role | null } | null>(null)
  const [perms, setPerms] = useState<Role | null>(null)
  const remove = useMutation({
    mutationFn: (id: number) => api.del(`/roles/${id}`),
    onSuccess: () => {
      toast.success('Role deleted')
      queryClient.invalidateQueries({ queryKey: ['roles'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })

  return (
    <>
      <PageHeader title="Roles" description="Roles decide which menus a user sees and which APIs they may call.">
        <Button onClick={() => setEditing({ role: null })}>
          <Plus /> New role
        </Button>
      </PageHeader>
      <Card>
        <CardContent>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Name</TableHead>
                <TableHead>Code</TableHead>
                <TableHead>Description</TableHead>
                <TableHead>Users</TableHead>
                <TableHead>Created</TableHead>
                <TableHead className="w-28 text-right">Actions</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {!roles?.length && <EmptyRow cols={6} loading={isLoading} />}
              {roles?.map((r) => (
                <TableRow key={r.id}>
                  <TableCell className="font-medium">{r.name}</TableCell>
                  <TableCell><code className="font-mono text-xs">{r.code}</code></TableCell>
                  <TableCell className="text-muted-foreground">{r.description || '–'}</TableCell>
                  <TableCell>{r.user_count}</TableCell>
                  <TableCell className="text-muted-foreground">{formatTime(r.created_at)}</TableCell>
                  <TableCell className="text-right">
                    <Button variant="ghost" size="icon-sm" aria-label="Permissions" onClick={() => setPerms(r)}>
                      <KeySquare />
                    </Button>
                    <Button variant="ghost" size="icon-sm" aria-label="Edit" onClick={() => setEditing({ role: r })}>
                      <Pencil />
                    </Button>
                    <ConfirmButton
                      title={`Delete role ${r.name}?`}
                      description={`${r.user_count} user(s) will lose this role.`}
                      disabled={r.code === 'admin'}
                      onConfirm={() => remove.mutate(r.id)}
                    />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </CardContent>
      </Card>
      {editing && <RoleDialog role={editing.role} onClose={() => setEditing(null)} />}
      {perms && <PermissionDialog key={perms.id} role={perms} onClose={() => setPerms(null)} />}
    </>
  )
}
