import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { KeySquare, Pencil, Plus } from 'lucide-react'
import { useMemo, useState } from 'react'
import { toast } from 'sonner'
import { ConfirmButton, Field, MethodBadge, PageHeader, useForm } from '@/components/common'
import { type Column, DataTable } from '@/components/data-table'
import { SearchInput } from '@/components/search-input'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Checkbox } from '@/components/ui/checkbox'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { Textarea } from '@/components/ui/textarea'
import { fmt, menuTitle, useT } from '@/i18n'
import { api } from '@/lib/api'
import { usePermission } from '@/lib/permission'
import { MenuIcon } from '@/lib/icons'
import { errorMessage, flattenMenus, formatTime, isPage } from '@/lib/queries'
import { TenantBadge, useTenants } from '@/lib/tenants'
import type { Api, DataScope, MenuNode, Page, Role } from '@/lib/types'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { cn } from '@/lib/utils'

function RoleDialog({ role, onClose }: { role: Role | null; onClose: () => void }) {
  const t = useT()
  const queryClient = useQueryClient()
  const form = useForm({ name: role?.name ?? '', code: role?.code ?? '', description: role?.description ?? '', home_path: role?.home_path ?? '/dashboard' })
  const { data: menus = [] } = useQuery({ queryKey: ['menus'], queryFn: () => api.get<MenuNode[]>('/menus') })
  const pages = flattenMenus(menus).filter(isPage).map((m) => ({ value: m.path, label: `${menuTitle(t, m.title)} · ${m.path}` }))
  const save = useMutation({
    mutationFn: () => (role ? api.put(`/roles/${role.id}`, form.value) : api.post('/roles', form.value)),
    onSuccess: () => {
      toast.success(role ? t.common.updated : t.common.created_ok)
      queryClient.invalidateQueries({ queryKey: ['roles'] })
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{role ? fmt(t.roles.edit, { name: role.name }) : t.roles.new}</DialogTitle>
        </DialogHeader>
        <form id="role-form" className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
          <div className="grid grid-cols-2 gap-4">
            <Field label={t.roles.name} htmlFor="r-name">
              <Input id="r-name" value={form.value.name} onChange={(e) => form.set('name', e.target.value)} required />
            </Field>
            <Field label={t.roles.code} htmlFor="r-code">
              <Input id="r-code" className="font-mono" value={form.value.code} disabled={role?.code === 'admin'} onChange={(e) => form.set('code', e.target.value)} required />
            </Field>
          </div>
          <Field label={t.roles.homePath}>
            <Select items={pages} value={form.value.home_path} onValueChange={(v) => v && form.set('home_path', String(v))}>
              <SelectTrigger className="w-full"><SelectValue /></SelectTrigger>
              <SelectContent>
                {pages.map((p) => <SelectItem key={p.value} value={p.value}>{p.label}</SelectItem>)}
              </SelectContent>
            </Select>
            <p className="text-xs text-muted-foreground">{t.roles.homeHint}</p>
          </Field>
          <Field label={t.roles.descriptionLabel} htmlFor="r-desc">
            <Textarea id="r-desc" value={form.value.description} onChange={(e) => form.set('description', e.target.value)} />
          </Field>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
          <Button type="submit" form="role-form" disabled={save.isPending}>{t.common.save}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function toggleIds(set: Set<number>, ids: number[], on: boolean) {
  const next = new Set(set)
  for (const id of ids) {
    if (on) next.add(id)
    else next.delete(id)
  }
  return next
}

/** A menu toggles its whole subtree. */
function MenuTree({ nodes, checked, onToggle, depth = 0 }: { nodes: MenuNode[]; checked: Set<number>; onToggle: (node: MenuNode, on: boolean) => void; depth?: number }) {
  const t = useT()
  return nodes.map((n) => {
    const ids = flattenMenus([n]).map((m) => m.id)
    const all = ids.every((id) => checked.has(id))
    const some = ids.some((id) => checked.has(id))
    return (
      <div key={n.id}>
        <Label className="rounded-md py-1.5 font-normal hover:bg-muted/60" style={{ paddingLeft: depth * 22 + 4 }}>
          <Checkbox checked={all} indeterminate={some && !all} onCheckedChange={(on) => onToggle(n, on)} />
          <MenuIcon name={n.icon} className="size-4 text-muted-foreground" />
          {menuTitle(t, n.title)}
          <span className="font-mono text-xs text-muted-foreground">{n.permission ?? n.path}</span>
          {n.permission && <Badge variant="secondary">{t.menuAdmin.typeButton}</Badge>}
          {n.hidden && <Badge variant="outline">{t.common.hidden}</Badge>}
        </Label>
        <MenuTree nodes={n.children} checked={checked} onToggle={onToggle} depth={depth + 1} />
      </div>
    )
  })
}

function PermissionDialog({ role, onClose }: { role: Role; onClose: () => void }) {
  const granted = useQuery({
    queryKey: ['role-perms', role.id],
    queryFn: async () => ({
      menus: await api.get<number[]>(`/roles/${role.id}/menus`),
      apis: await api.get<number[]>(`/roles/${role.id}/apis`),
      data: await api.get<{ scope: DataScope; role_ids: number[] }>(`/roles/${role.id}/data-scope`),
    }),
    gcTime: 0,
  })
  if (!granted.data) return null
  return <PermissionEditor role={role} granted={granted.data} onClose={onClose} />
}

function PermissionEditor({
  role, granted, onClose,
}: { role: Role; granted: { menus: number[]; apis: number[]; data: { scope: DataScope; role_ids: number[] } }; onClose: () => void }) {
  const t = useT()
  const { data: menus = [] } = useQuery({ queryKey: ['menus'], queryFn: () => api.get<MenuNode[]>('/menus') })
  const { data: apis } = useQuery({ queryKey: ['apis', 'all'], queryFn: () => api.get<Page<Api>>('/apis', { page_size: 500 }) })
  const [menuIds, setMenuIds] = useState(() => new Set(granted.menus))
  const [apiIds, setApiIds] = useState(() => new Set(granted.apis))
  const [apiFilter, setApiFilter] = useState('')
  const [scope, setScope] = useState<DataScope>(granted.data.scope)
  const [scopeRoles, setScopeRoles] = useState(() => new Set(granted.data.role_ids))
  const { data: roles = [] } = useQuery({ queryKey: ['roles'], queryFn: () => api.get<Role[]>('/roles') })
  const queryClient = useQueryClient()

  const groups = useMemo(() => {
    const q = apiFilter.toLowerCase()
    const map = new Map<string, Api[]>()
    for (const a of apis?.list ?? []) {
      if (q && !`${a.method} ${a.path} ${a.description} ${a.api_group}`.toLowerCase().includes(q)) continue
      map.set(a.api_group, [...(map.get(a.api_group) ?? []), a])
    }
    return [...map.entries()]
  }, [apis, apiFilter])
  const allMenuIds = flattenMenus(menus).map((m) => m.id)
  const visibleApiIds = groups.flatMap(([, items]) => items.map((a) => a.id))

  const save = useMutation({
    mutationFn: async () => {
      await api.put(`/roles/${role.id}/menus`, { ids: [...menuIds] })
      await api.put(`/roles/${role.id}/apis`, { ids: [...apiIds] })
      await api.put(`/roles/${role.id}/data-scope`, { scope, role_ids: [...scopeRoles] })
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['roles'] })
      toast.success(t.roles.permissionsSaved)
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{fmt(t.roles.permissionsOf, { name: role.name })}</DialogTitle>
          {role.code === 'admin' && <DialogDescription>{t.roles.adminNote}</DialogDescription>}
        </DialogHeader>
        <Tabs defaultValue="menus">
          <TabsList>
            <TabsTrigger value="menus">{fmt(t.roles.menusTab, { count: menuIds.size })}</TabsTrigger>
            <TabsTrigger value="apis">{fmt(t.roles.apisTab, { count: apiIds.size })}</TabsTrigger>
            <TabsTrigger value="data">{t.roles.dataTab}</TabsTrigger>
          </TabsList>
          <TabsContent value="data" className="grid gap-3">
            <p className="text-sm text-muted-foreground">{t.roles.dataHint}</p>
            <div role="radiogroup" aria-label={t.roles.dataScope} className="grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
              {(['all', 'roles', 'self', 'dept', 'dept_and_below'] as const).map((s) => (
                <button
                  key={s}
                  type="button"
                  role="radio"
                  aria-checked={scope === s}
                  onClick={() => setScope(s)}
                  className={cn(
                    'grid gap-1 rounded-lg border p-3 text-left transition hover:bg-muted/50',
                    scope === s && 'border-primary bg-primary/5 ring-1 ring-primary',
                  )}
                >
                  <span className="text-sm font-medium">{t.roles.scopes[s]}</span>
                  <span className="text-xs text-muted-foreground">{t.roles.scopeHints[s]}</span>
                </button>
              ))}
            </div>
            {scope === 'roles' && (
              <div className="grid gap-1.5 rounded-md border p-3">
                {roles.map((r) => (
                  <Label key={r.id} className="font-normal">
                    <Checkbox checked={scopeRoles.has(r.id)} onCheckedChange={(on) => setScopeRoles((s) => toggleIds(s, [r.id], on))} />
                    {r.name}
                    <code className="font-mono text-xs text-muted-foreground">{r.code}</code>
                  </Label>
                ))}
              </div>
            )}
          </TabsContent>
          <TabsContent value="menus" className="grid gap-2">
            <div className="flex gap-2">
              <Button variant="outline" size="xs" onClick={() => setMenuIds(new Set(allMenuIds))}>{t.roles.selectAll}</Button>
              <Button variant="outline" size="xs" onClick={() => setMenuIds(new Set())}>{t.roles.clearAll}</Button>
            </div>
            <div className="max-h-[50vh] overflow-y-auto rounded-md border p-2">
              <MenuTree nodes={menus} checked={menuIds} onToggle={(node, on) => setMenuIds((s) => toggleIds(s, flattenMenus([node]).map((m) => m.id), on))} />
            </div>
          </TabsContent>
          <TabsContent value="apis" className="grid gap-2">
            <div className="flex flex-wrap items-center gap-2">
              <SearchInput value={apiFilter} onChange={setApiFilter} placeholder={t.roles.filterApis} className="sm:w-56" />
              <Button variant="outline" size="xs" onClick={() => setApiIds((s) => toggleIds(s, visibleApiIds, true))}>{t.roles.selectAll}</Button>
              <Button variant="outline" size="xs" onClick={() => setApiIds((s) => toggleIds(s, visibleApiIds, false))}>{t.roles.clearAll}</Button>
            </div>
            <div className="max-h-[50vh] space-y-4 overflow-y-auto rounded-md border p-3">
              {groups.map(([group, items]) => {
                const ids = items.map((a) => a.id)
                const all = ids.every((id) => apiIds.has(id))
                const some = ids.some((id) => apiIds.has(id))
                return (
                  <div key={group}>
                    <Label className="mb-1 font-semibold">
                      <Checkbox checked={all} indeterminate={some && !all} onCheckedChange={(on) => setApiIds((s) => toggleIds(s, ids, on))} />
                      {group || t.roles.ungrouped}
                      <span className="text-xs font-normal text-muted-foreground">{ids.filter((id) => apiIds.has(id)).length}/{ids.length}</span>
                    </Label>
                    <div className="grid gap-1 pl-6">
                      {items.map((a) => (
                        <Label key={a.id} className="font-normal">
                          <Checkbox checked={apiIds.has(a.id)} onCheckedChange={(on) => setApiIds((s) => toggleIds(s, [a.id], on))} />
                          <MethodBadge method={a.method} />
                          <span className="font-mono text-xs">{a.path}</span>
                          <span className="text-muted-foreground">{a.description}</span>
                        </Label>
                      ))}
                    </div>
                  </div>
                )
              })}
              {groups.length === 0 && <p className="py-6 text-center text-sm text-muted-foreground">{t.common.noData}</p>}
            </div>
          </TabsContent>
        </Tabs>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
          <Button onClick={() => save.mutate()} disabled={save.isPending}>{t.common.save}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default function RolesPage() {
  const tenants = useTenants()
  const t = useT()
  const queryClient = useQueryClient()
  const can = usePermission()
  const query = useQuery({ queryKey: ['roles'], queryFn: () => api.get<Role[]>('/roles') })
  const [editing, setEditing] = useState<{ role: Role | null } | null>(null)
  const [perms, setPerms] = useState<Role | null>(null)
  const remove = useMutation({
    mutationFn: (id: number) => api.del(`/roles/${id}`),
    onSuccess: () => {
      toast.success(t.common.deleted)
      queryClient.invalidateQueries({ queryKey: ['roles'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })

  const columns: Column<Role>[] = [
    { id: 'name', header: t.roles.name, fixed: true, cell: (r) => <span className="font-medium">{r.name}</span> },
    { id: 'code', header: t.roles.code, cell: (r) => <code className="rounded bg-muted px-1.5 py-0.5 font-mono text-xs">{r.code}</code> },
    { id: 'description', header: t.roles.descriptionLabel, cell: (r) => <span className="text-muted-foreground">{r.description || '–'}</span> },
    {
      id: 'scope',
      header: t.roles.dataScope,
      cell: (r) => <Badge variant={r.data_scope === 'all' ? 'secondary' : 'outline'}>{t.roles.scopes[r.data_scope]}</Badge>,
    },
    { id: 'home', header: t.roles.homePath, defaultHidden: true, cell: (r) => <code className="font-mono text-xs">{r.home_path}</code> },
    ...(tenants.length > 0 ? [{ id: 'tenant', header: t.tenants.tenant, cell: (r: Role) => <TenantBadge id={r.tenant_id} tenants={tenants} /> }] : []),
    { id: 'users', header: t.roles.users, cell: (r) => <Badge variant="secondary" className="tabular-nums">{r.user_count}</Badge> },
    { id: 'created', header: t.common.created, cell: (r) => <span className="text-muted-foreground">{formatTime(r.created_at)}</span> },
    {
      id: 'actions',
      header: t.common.actions,
      fixed: true,
      className: 'w-48 text-right',
      cell: (r) => (
        <div className="flex justify-end">
          {can('system:role:grant') && (
            <Button variant="ghost" size="sm" onClick={() => setPerms(r)}>
              <KeySquare /> {t.roles.permissions}
            </Button>
          )}
          {can('system:role:edit') && (
            <Button variant="ghost" size="icon-sm" aria-label={t.common.edit} title={t.common.edit} onClick={() => setEditing({ role: r })}>
              <Pencil />
            </Button>
          )}
          {can('system:role:delete') && (
            <ConfirmButton
              title={fmt(t.roles.deleteConfirm, { name: r.name })}
              description={fmt(t.roles.deleteHint, { count: r.user_count })}
              disabled={r.code === 'admin'}
              onConfirm={() => remove.mutate(r.id)}
            />
          )}
        </div>
      ),
    },
  ]

  return (
    <>
      <PageHeader title={t.roles.title} description={t.roles.description} />
      <Card>
        <CardContent>
          <DataTable
            id="roles"
            columns={columns}
            rows={query.data}
            rowKey={(r) => r.id}
            loading={query.isFetching}
            onRefresh={() => query.refetch()}
            actions={
              can('system:role:create') && (
                <Button size="sm" onClick={() => setEditing({ role: null })}>
                  <Plus /> {t.roles.new}
                </Button>
              )
            }
          />
        </CardContent>
      </Card>
      {editing && <RoleDialog role={editing.role} onClose={() => setEditing(null)} />}
      {perms && <PermissionDialog key={perms.id} role={perms} onClose={() => setPerms(null)} />}
    </>
  )
}
