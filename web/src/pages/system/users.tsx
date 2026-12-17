import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Ban, CircleCheck, FileSpreadsheet, KeyRound, Pencil, Plus, Send, Trash2, Upload } from 'lucide-react'
import { useRef, useState } from 'react'
import { toast } from 'sonner'
import { ConfirmButton, Field, PageHeader, useForm } from '@/components/common'
import { ExportButton } from '@/components/export-button'
import { TemplateExportMenu } from '@/components/template-export-menu'
import { type Column, DataTable, usePaging } from '@/components/data-table'
import { FilterSelect } from '@/components/filter-select'
import { SearchInput } from '@/components/search-input'
import { SendNotificationDialog } from '@/components/send-notification'
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Checkbox } from '@/components/ui/checkbox'
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { usePermission } from '@/lib/permission'
import { errorMessage, formatTime, useMe } from '@/lib/queries'
import { TenantBadge, useTenants } from '@/lib/tenants'
import type { Page, Role, User } from '@/lib/types'

interface UserForm {
  username: string
  password: string
  nickname: string
  email: string
  phone: string
  enabled: boolean
  role_ids: number[]
  tenant_id: number
  dept_id: number | null
  position_id: number | null
}

const EMPTY: UserForm = { username: '', password: '', nickname: '', email: '', phone: '', enabled: true, role_ids: [], tenant_id: 0, dept_id: null, position_id: null }

interface ImportResult {
  created: number
  skipped: number
  errors: { row: number; message: string }[]
}

function ImportDialog({ onClose }: { onClose: () => void }) {
  const t = useT()
  const queryClient = useQueryClient()
  const input = useRef<HTMLInputElement>(null)
  const [file, setFile] = useState<File | null>(null)
  const [result, setResult] = useState<ImportResult | null>(null)
  const run = useMutation({
    mutationFn: (f: File) => api.upload<ImportResult>('/users/import', [f]),
    onSuccess: (r) => {
      setResult(r)
      queryClient.invalidateQueries({ queryKey: ['users'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent>
        <DialogHeader><DialogTitle>{t.users.importTitle}</DialogTitle></DialogHeader>
        <ol className="grid list-decimal gap-1 pl-5 text-sm text-muted-foreground">
          <li>
            {t.users.importStep1}{' '}
            <button type="button" className="font-medium text-primary underline-offset-4 hover:underline" onClick={() => api.download('/users/import-template').catch((e) => toast.error(errorMessage(e)))}>
              {t.users.downloadTemplate}
            </button>
          </li>
          <li>{t.users.importStep2}</li>
        </ol>
        <button
          type="button"
          onClick={() => input.current?.click()}
          className="grid place-items-center gap-1 rounded-lg border-2 border-dashed px-4 py-8 text-sm text-muted-foreground transition hover:border-primary/50 hover:bg-muted/40"
        >
          <FileSpreadsheet className="size-8 text-primary/70" strokeWidth={1.5} />
          {file ? <span className="font-medium text-foreground">{file.name}</span> : t.users.pickFile}
        </button>
        <input
          ref={input}
          type="file"
          hidden
          accept=".xlsx,.xls,.ods"
          onChange={(e) => {
            setFile(e.target.files?.[0] ?? null)
            setResult(null)
            e.target.value = ''
          }}
        />
        {result && (
          <div className="grid gap-2 rounded-md border p-3 text-sm">
            <p>{fmt(t.users.importResult, { created: result.created, skipped: result.skipped, failed: result.errors.length })}</p>
            {result.errors.length > 0 && (
              <ul className="max-h-40 overflow-y-auto text-xs text-destructive">
                {result.errors.map((e) => <li key={e.row}>{fmt(t.users.importRowError, { row: e.row })} {e.message}</li>)}
              </ul>
            )}
          </div>
        )}
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{result ? t.common.close : t.common.cancel}</Button>
          <Button disabled={!file || run.isPending} onClick={() => file && run.mutate(file)}>
            <Upload /> {run.isPending ? t.users.importing : t.common.import}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

const useRoles = (enabled = true) => useQuery({ queryKey: ['roles'], queryFn: () => api.get<Role[]>('/roles'), enabled })

interface DeptPick {
  id: number
  name: string
  enabled: boolean
}

const useDepartments = () =>
  useQuery({
    queryKey: ['departments'],
    queryFn: () => api.get<{ list: DeptPick[] }>('/departments'),
  })

const usePositions = () => useQuery({ queryKey: ['positions'], queryFn: () => api.get<{ id: number; name: string; enabled: boolean }[]>('/positions') })

function UserDialog({ user, onClose }: { user: User | null; onClose: () => void }) {
  const t = useT()
  const queryClient = useQueryClient()
  const { data: allRoles = [] } = useRoles()
  const { data: deptData } = useDepartments()
  const { data: positions = [] } = usePositions()
  const tenants = useTenants()
  const form = useForm<UserForm>(
    user
      ? {
        ...EMPTY,
        username: user.username,
        nickname: user.nickname,
        email: user.email ?? '',
        phone: user.phone ?? '',
        enabled: user.enabled,
        role_ids: user.roles.map((r) => r.id),
        tenant_id: user.tenant_id,
        dept_id: user.dept_id,
        position_id: user.position_id,
      }
      : EMPTY,
  )
  // A user holds roles of their own tenant only.
  const roles = tenants.length === 0 ? allRoles : allRoles.filter((r) => r.tenant_id === form.value.tenant_id)
  const save = useMutation({
    mutationFn: () => (user ? api.put(`/users/${user.id}`, form.value) : api.post('/users', form.value)),
    onSuccess: () => {
      toast.success(user ? t.common.updated : t.common.created_ok)
      queryClient.invalidateQueries({ queryKey: ['users'] })
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const toggleRole = (id: number, on: boolean) =>
    form.set('role_ids', on ? [...form.value.role_ids, id] : form.value.role_ids.filter((r) => r !== id))

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{user ? fmt(t.users.edit, { name: user.username }) : t.users.new}</DialogTitle>
        </DialogHeader>
        <form id="user-form" className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
          <div className="grid grid-cols-2 gap-4">
            <Field label={t.users.username} htmlFor="u-username">
              <Input id="u-username" value={form.value.username} disabled={!!user} onChange={(e) => form.set('username', e.target.value)} required />
            </Field>
            <Field label={t.users.nickname} htmlFor="u-nickname">
              <Input id="u-nickname" value={form.value.nickname} onChange={(e) => form.set('nickname', e.target.value)} />
            </Field>
          </div>
          {!user && (
            <Field label={t.users.password} htmlFor="u-password">
              <Input id="u-password" type="password" autoComplete="new-password" minLength={6} value={form.value.password} onChange={(e) => form.set('password', e.target.value)} required />
            </Field>
          )}
          <div className="grid grid-cols-2 gap-4">
            <Field label={t.users.email} htmlFor="u-email">
              <Input id="u-email" type="email" value={form.value.email} onChange={(e) => form.set('email', e.target.value)} />
            </Field>
            <Field label={t.users.phone} htmlFor="u-phone">
              <Input id="u-phone" value={form.value.phone} onChange={(e) => form.set('phone', e.target.value)} />
            </Field>
          </div>
          {!user && tenants.length > 0 && (
            <Field label={t.tenants.tenant}>
              <Select
                items={[{ value: '0', label: t.tenants.platform }, ...tenants.map((x) => ({ value: String(x.id), label: x.name }))]}
                value={String(form.value.tenant_id)}
                onValueChange={(v) => { form.set('tenant_id', Number(v)); form.set('role_ids', []) }}
              >
                <SelectTrigger className="w-full"><SelectValue /></SelectTrigger>
                <SelectContent>
                  <SelectItem value="0">{t.tenants.platform}</SelectItem>
                  {tenants.map((x) => <SelectItem key={x.id} value={String(x.id)}>{x.name}</SelectItem>)}
                </SelectContent>
              </Select>
            </Field>
          )}
          <div className="grid grid-cols-2 gap-4">
            <Field label={t.positions.department}>
              <Select
                items={[{ value: '', label: t.common.none }]}
                value={form.value.dept_id == null ? '' : String(form.value.dept_id)}
                onValueChange={(v) => form.set('dept_id', v ? Number(v) : null)}
              >
                <SelectTrigger className="w-full"><SelectValue placeholder={t.common.none} /></SelectTrigger>
                <SelectContent>
                  <SelectItem value="">{t.common.none}</SelectItem>
                  {(deptData?.list ?? []).filter((d) => d.enabled).map((d) => (
                    <SelectItem key={d.id} value={String(d.id)}>{d.name}</SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </Field>
            <Field label={t.positions.position}>
              <Select
                items={[{ value: '', label: t.common.none }]}
                value={form.value.position_id == null ? '' : String(form.value.position_id)}
                onValueChange={(v) => form.set('position_id', v ? Number(v) : null)}
              >
                <SelectTrigger className="w-full"><SelectValue placeholder={t.common.none} /></SelectTrigger>
                <SelectContent>
                  <SelectItem value="">{t.common.none}</SelectItem>
                  {positions.filter((p) => p.enabled).map((p) => (
                    <SelectItem key={p.id} value={String(p.id)}>{p.name}</SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </Field>
          </div>
          <Field label={t.users.roles}>
            <div className="flex flex-wrap gap-4">
              {roles.map((r) => (
                <Label key={r.id} className="font-normal">
                  <Checkbox checked={form.value.role_ids.includes(r.id)} onCheckedChange={(on) => toggleRole(r.id, on)} />
                  {r.name}
                </Label>
              ))}
            </div>
          </Field>
          <Label className="font-normal">
            <Switch checked={form.value.enabled} onCheckedChange={(on) => form.set('enabled', on)} />
            {t.common.enabled}
          </Label>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
          <Button type="submit" form="user-form" disabled={save.isPending}>{t.common.save}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function PasswordDialog({ user, onClose }: { user: User; onClose: () => void }) {
  const t = useT()
  const [password, setPassword] = useState('')
  const reset = useMutation({
    mutationFn: () => api.put(`/users/${user.id}/password`, { password }),
    onSuccess: () => {
      toast.success(t.users.resetDone)
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-sm">
        <DialogHeader>
          <DialogTitle>{fmt(t.users.resetFor, { name: user.username })}</DialogTitle>
        </DialogHeader>
        <form id="pwd-form" onSubmit={(e) => { e.preventDefault(); reset.mutate() }}>
          <Field label={t.users.newPassword} htmlFor="reset-pwd">
            <Input id="reset-pwd" type="password" autoComplete="new-password" minLength={6} value={password} onChange={(e) => setPassword(e.target.value)} required />
          </Field>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
          <Button type="submit" form="pwd-form" disabled={reset.isPending}>{t.users.reset}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default function UsersPage() {
  const tenants = useTenants()
  const t = useT()
  const queryClient = useQueryClient()
  const { data: me } = useMe()
  const { data: roles = [] } = useRoles()
  const can = usePermission()
  const paging = usePaging()
  const [filters, setFilters] = useState({ keyword: '', enabled: '', role_id: '' })
  const [selected, setSelected] = useState<Set<number | string>>(new Set())
  const [editing, setEditing] = useState<{ user: User | null } | null>(null)
  const [resetting, setResetting] = useState<User | null>(null)
  const [importing, setImporting] = useState(false)
  const [notifying, setNotifying] = useState<{ ids?: number[] } | null>(null)

  const query = useQuery({
    queryKey: ['users', paging.page, paging.pageSize, filters],
    queryFn: () => api.get<Page<User>>('/users', { page: paging.page, page_size: paging.pageSize, ...filters }),
    placeholderData: keepPreviousData,
  })
  const filter = (patch: Partial<typeof filters>) => {
    paging.reset()
    setSelected(new Set())
    setFilters((f) => ({ ...f, ...patch }))
  }
  const done = (msg: string) => {
    toast.success(msg)
    setSelected(new Set())
    queryClient.invalidateQueries({ queryKey: ['users'] })
  }
  const setStatus = useMutation({
    mutationFn: ({ ids, enabled }: { ids: number[]; enabled: boolean }) => api.put('/users/status', { ids, enabled }),
    onSuccess: () => done(t.users.statusChanged),
    onError: (e) => toast.error(errorMessage(e)),
  })
  const remove = useMutation({
    mutationFn: (ids: number[]) => api.del('/users', { ids }),
    onSuccess: () => done(t.common.deleted),
    onError: (e) => toast.error(errorMessage(e)),
  })
  const selectedIds = [...selected] as number[]

  const columns: Column<User>[] = [
    {
      id: 'user',
      header: t.users.username,
      fixed: true,
      cell: (u) => (
        <div className="flex items-center gap-3">
          <Avatar className="size-8">
            {u.avatar && <AvatarImage src={u.avatar} alt={u.nickname} />}
            <AvatarFallback className="text-xs">{(u.nickname || u.username).slice(0, 1).toUpperCase()}</AvatarFallback>
          </Avatar>
          <div className="grid leading-tight">
            <span className="font-medium">{u.username}</span>
            <span className="text-xs text-muted-foreground">{u.nickname}</span>
          </div>
        </div>
      ),
    },
    ...(tenants.length > 0 ? [{ id: 'tenant', header: t.tenants.tenant, cell: (u: User) => <TenantBadge id={u.tenant_id} tenants={tenants} /> }] : []),
    { id: 'roles', header: t.users.roles, cell: (u) => <div className="flex flex-wrap gap-1">{u.roles.map((r) => <Badge key={r.id} variant="secondary">{r.name}</Badge>)}</div> },
    { id: 'email', header: t.users.email, cell: (u) => u.email || <span className="text-muted-foreground">–</span> },
    { id: 'phone', header: t.users.phone, cell: (u) => u.phone || <span className="text-muted-foreground">–</span>, defaultHidden: true },
    {
      id: 'status',
      header: t.users.status,
      cell: (u) => (
        <Switch
          checked={u.enabled}
          disabled={u.id === me?.id || setStatus.isPending || !can('system:user:edit')}
          onCheckedChange={(enabled) => setStatus.mutate({ ids: [u.id], enabled })}
          aria-label={t.users.status}
        />
      ),
    },
    { id: 'created', header: t.common.created, cell: (u) => <span className="text-muted-foreground">{formatTime(u.created_at)}</span> },
    {
      id: 'actions',
      header: t.common.actions,
      fixed: true,
      className: 'w-32 text-right',
      cell: (u) => (
        <div className="flex justify-end">
          {can('system:user:edit') && (
            <Button variant="ghost" size="icon-sm" aria-label={t.common.edit} title={t.common.edit} onClick={() => setEditing({ user: u })}>
              <Pencil />
            </Button>
          )}
          {can('system:user:reset-password') && (
            <Button variant="ghost" size="icon-sm" aria-label={t.users.resetPassword} title={t.users.resetPassword} onClick={() => setResetting(u)}>
              <KeyRound />
            </Button>
          )}
          {can('system:user:delete') && (
            <ConfirmButton
              title={fmt(t.users.deleteConfirm, { name: u.username })}
              description={t.common.cannotUndo}
              disabled={u.id === me?.id}
              onConfirm={() => remove.mutate([u.id])}
            />
          )}
        </div>
      ),
    },
  ]

  return (
    <>
      <PageHeader title={t.users.title} description={t.users.description} />
      <Card>
        <CardContent>
          <DataTable
            id="users"
            columns={
              can('system:user:edit') || can('system:user:reset-password') || can('system:user:delete')
                ? columns
                : columns.filter((c) => c.id !== 'actions')
            }
            rows={query.data?.list}
            rowKey={(u) => u.id}
            loading={query.isFetching}
            onRefresh={() => query.refetch()}
            pagination={paging.props(query.data?.total ?? 0)}
            selection={can('system:user:edit') || can('system:user:delete') || can('system:notification:send') ? { selected, onChange: setSelected, disabled: (u) => u.id === me?.id } : undefined}
            filters={
              <>
                <SearchInput value={filters.keyword} onChange={(keyword) => filter({ keyword })} placeholder={t.users.searchPlaceholder} />
                <FilterSelect
                  value={filters.enabled}
                  onChange={(enabled) => filter({ enabled })}
                  allLabel={t.users.allStatus}
                  options={[{ value: 'true', label: t.common.enabled }, { value: 'false', label: t.common.disabled }]}
                />
                <FilterSelect
                  value={filters.role_id}
                  onChange={(role_id) => filter({ role_id })}
                  allLabel={t.users.allRoles}
                  options={roles.map((r) => ({ value: String(r.id), label: r.name }))}
                />
              </>
            }
            actions={
              <>
                {can('system:notification:send') && (
                  <Button variant="outline" size="sm" onClick={() => setNotifying({})}><Send /> {t.notifications.send}</Button>
                )}
                {can('system:user:import') && (
                  <Button variant="outline" size="sm" onClick={() => setImporting(true)}><Upload /> {t.common.import}</Button>
                )}
                {can('system:user:export') && <ExportButton path="/users/export" query={filters} />}
                <TemplateExportMenu table="sys_users" query={filters} onImported={() => queryClient.invalidateQueries({ queryKey: ['users'] })} />
                {can('system:user:create') && (
                  <Button size="sm" onClick={() => setEditing({ user: null })}>
                    <Plus /> {t.users.new}
                  </Button>
                )}
              </>
            }
            batchActions={
              <>
                {can('system:notification:send') && (
                  <Button variant="ghost" size="sm" onClick={() => setNotifying({ ids: selectedIds })}><Send /> {t.notifications.send}</Button>
                )}
                {can('system:user:edit') && (
                  <>
                    <Button variant="ghost" size="sm" onClick={() => setStatus.mutate({ ids: selectedIds, enabled: true })}>
                      <CircleCheck /> {t.users.enable}
                    </Button>
                    <Button variant="ghost" size="sm" onClick={() => setStatus.mutate({ ids: selectedIds, enabled: false })}>
                      <Ban /> {t.users.disable}
                    </Button>
                  </>
                )}
                {can('system:user:delete') && (
                  <ConfirmButton
                    title={fmt(t.common.batchDeleteConfirm, { count: selected.size })}
                    description={t.common.cannotUndo}
                    onConfirm={() => remove.mutate(selectedIds)}
                    trigger={<Button variant="ghost" size="sm" className="text-destructive"><Trash2 /> {t.common.batchDelete}</Button>}
                  />
                )}
              </>
            }
          />
        </CardContent>
      </Card>
      {editing && <UserDialog user={editing.user} onClose={() => setEditing(null)} />}
      {resetting && <PasswordDialog user={resetting} onClose={() => setResetting(null)} />}
      {notifying && <SendNotificationDialog userIds={notifying.ids} roles={roles} onClose={() => setNotifying(null)} />}
      {importing && <ImportDialog onClose={() => setImporting(false)} />}
    </>
  )
}
