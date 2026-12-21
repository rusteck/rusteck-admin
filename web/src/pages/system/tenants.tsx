import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Download, Pencil, Plus, Skull } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { ConfirmButton, Field, PageHeader, useForm } from '@/components/common'
import { type Column, DataTable, usePaging } from '@/components/data-table'
import { SearchInput } from '@/components/search-input'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from '@/components/ui/alert-dialog'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import { Textarea } from '@/components/ui/textarea'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { usePermission } from '@/lib/permission'
import { errorMessage, formatTime } from '@/lib/queries'
import type { Tenant } from '@/lib/tenants'
import type { Page, Role } from '@/lib/types'

interface TenantForm {
  code: string
  name: string
  enabled: boolean
  /** yyyy-mm-dd, or empty for no end. */
  expires: string
  max_users: string
  remark: string
  admin_username: string
  admin_password: string
  template_role_id: string
}

const EMPTY: TenantForm = {
  code: '', name: '', enabled: true, expires: '', max_users: '', remark: '', admin_username: '', admin_password: '', template_role_id: '',
}

function TenantDialog({ tenant, onClose }: { tenant: Tenant | null; onClose: () => void }) {
  const t = useT()
  const s = t.tenants
  const queryClient = useQueryClient()
  const { data: roles = [] } = useQuery({ queryKey: ['roles'], queryFn: () => api.get<Role[]>('/roles'), enabled: !tenant })
  const form = useForm<TenantForm>(
    tenant
      ? {
          ...EMPTY,
          code: tenant.code,
          name: tenant.name,
          enabled: tenant.enabled,
          expires: tenant.expires_at ? tenant.expires_at.slice(0, 10) : '',
          max_users: tenant.max_users?.toString() ?? '',
          remark: tenant.remark ?? '',
        }
      : EMPTY,
  )
  const v = form.value
  const save = useMutation({
    mutationFn: () => {
      const body = {
        name: v.name,
        enabled: v.enabled,
        // End of that day, in the viewer's time zone.
        expires_at: v.expires ? new Date(`${v.expires}T23:59:59`).toISOString() : null,
        max_users: v.max_users ? Number(v.max_users) : null,
        remark: v.remark,
      }
      if (tenant) return api.put(`/tenants/${tenant.id}`, body)
      return api.post('/tenants', {
        ...body,
        code: v.code,
        admin_username: v.admin_username,
        admin_password: v.admin_password,
        template_role_id: v.template_role_id ? Number(v.template_role_id) : null,
      })
    },
    onSuccess: () => {
      toast.success(tenant ? t.common.updated : t.common.created_ok)
      queryClient.invalidateQueries({ queryKey: ['tenants'] })
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const platformRoles = roles.filter((r) => r.tenant_id === 0 && r.code !== 'admin')
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{tenant ? fmt(s.edit, { name: tenant.name }) : s.new}</DialogTitle>
          <DialogDescription>{tenant ? s.editHint : s.newHint}</DialogDescription>
        </DialogHeader>
        <form id="tenant-form" className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
          <div className="grid grid-cols-2 gap-4">
            <Field label={s.code} htmlFor="tn-code">
              <Input id="tn-code" className="font-mono" value={v.code} disabled={!!tenant} required maxLength={32}
                onChange={(e) => form.set('code', e.target.value.replace(/[^A-Za-z0-9_-]/g, ''))} />
            </Field>
            <Field label={s.name} htmlFor="tn-name">
              <Input id="tn-name" value={v.name} required onChange={(e) => form.set('name', e.target.value)} />
            </Field>
            <Field label={s.expires} htmlFor="tn-exp" hint={s.expiresHint}>
              <Input id="tn-exp" type="date" value={v.expires} onChange={(e) => form.set('expires', e.target.value)} />
            </Field>
            <Field label={s.maxUsers} htmlFor="tn-max" hint={s.maxUsersHint}>
              <Input id="tn-max" type="number" min={1} value={v.max_users} onChange={(e) => form.set('max_users', e.target.value)} />
            </Field>
          </div>
          {!tenant && (
            <>
              <div className="grid grid-cols-2 gap-4">
                <Field label={s.adminUsername} htmlFor="tn-admin">
                  <Input id="tn-admin" autoComplete="off" value={v.admin_username} required onChange={(e) => form.set('admin_username', e.target.value)} />
                </Field>
                <Field label={s.adminPassword} htmlFor="tn-pass">
                  <Input id="tn-pass" type="password" autoComplete="new-password" minLength={8} value={v.admin_password} required
                    onChange={(e) => form.set('admin_password', e.target.value)} />
                </Field>
              </div>
              <Field label={s.template} hint={s.templateHint}>
                <Select
                  items={[{ value: '', label: s.defaultPackage }, ...platformRoles.map((r) => ({ value: String(r.id), label: r.name }))]}
                  value={v.template_role_id}
                  onValueChange={(x) => form.set('template_role_id', x ? String(x) : '')}
                >
                  <SelectTrigger className="w-full"><SelectValue /></SelectTrigger>
                  <SelectContent>
                    <SelectItem value="">{s.defaultPackage}</SelectItem>
                    {platformRoles.map((r) => <SelectItem key={r.id} value={String(r.id)}>{r.name}</SelectItem>)}
                  </SelectContent>
                </Select>
              </Field>
            </>
          )}
          <Field label={s.remark} htmlFor="tn-remark">
            <Textarea id="tn-remark" rows={2} value={v.remark} onChange={(e) => form.set('remark', e.target.value)} />
          </Field>
          <Label className="font-normal">
            <Switch checked={v.enabled} onCheckedChange={(on) => form.set('enabled', on)} />
            {t.common.enabled}
          </Label>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
          <Button type="submit" form="tenant-form" disabled={save.isPending}>{t.common.save}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function DestroyTenantButton({ tenant, onDone }: { tenant: Tenant; onDone: () => void }) {
  const t = useT()
  const s = t.tenants
  const [open, setOpen] = useState(false)
  const [confirm, setConfirm] = useState('')
  const destroy = useMutation({
    mutationFn: () => api.post(`/tenants/${tenant.id}/destroy`, { confirm: confirm.trim() }),
    onSuccess: () => {
      toast.success(t.common.deleted)
      setOpen(false)
      setConfirm('')
      onDone()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const ok = confirm.trim() === tenant.name
  return (
    <AlertDialog open={open} onOpenChange={(v) => { setOpen(v); if (!v) setConfirm('') }}>
      <AlertDialogTrigger
        render={<Button variant="ghost" size="icon-sm" title={s.destroy} aria-label={s.destroy} className="text-destructive" disabled={tenant.id === 0} />}
      >
        <Skull />
      </AlertDialogTrigger>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>{fmt(s.destroyConfirm, { name: tenant.name })}</AlertDialogTitle>
          <AlertDialogDescription>{s.destroyHint}</AlertDialogDescription>
        </AlertDialogHeader>
        <Field label={s.destroyTypeName} htmlFor={`destroy-${tenant.id}`}>
          <Input id={`destroy-${tenant.id}`} value={confirm} autoComplete="off" onChange={(e) => setConfirm(e.target.value)} />
        </Field>
        <AlertDialogFooter>
          <AlertDialogCancel>{t.common.cancel}</AlertDialogCancel>
          <AlertDialogAction variant="destructive" disabled={!ok || destroy.isPending} onClick={() => destroy.mutate()}>
            {s.destroy}
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  )
}

export default function TenantsPage() {
  const t = useT()
  const s = t.tenants
  const can = usePermission()
  const queryClient = useQueryClient()
  const paging = usePaging(20)
  const [keyword, setKeyword] = useState('')
  const [editing, setEditing] = useState<{ tenant: Tenant | null } | null>(null)
  const query = useQuery({
    queryKey: ['tenants', paging.page, paging.pageSize, keyword],
    queryFn: () => api.get<Page<Tenant>>('/tenants', { page: paging.page, page_size: paging.pageSize, keyword }),
    placeholderData: keepPreviousData,
  })
  const exportTenant = async (id: number) => {
    try {
      await api.download(`/tenants/${id}/export`)
      toast.success(s.exported)
    } catch (e) {
      toast.error(errorMessage(e))
    }
  }
  const remove = useMutation({
    mutationFn: (id: number) => api.del(`/tenants/${id}`),
    onSuccess: () => {
      toast.success(t.common.deleted)
      queryClient.invalidateQueries({ queryKey: ['tenants'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const expired = (x: Tenant) => !!x.expires_at && new Date(x.expires_at) < new Date()
  const columns: Column<Tenant>[] = [
    {
      id: 'name',
      header: s.name,
      fixed: true,
      cell: (x) => (
        <div className="grid leading-tight">
          <span className="font-medium">{x.name}</span>
          <code className="font-mono text-xs text-muted-foreground">{x.code}</code>
        </div>
      ),
    },
    {
      id: 'status',
      header: s.status,
      cell: (x) =>
        !x.enabled ? <Badge variant="outline">{t.common.disabled}</Badge>
          : expired(x) ? <Badge variant="destructive">{s.expired}</Badge>
            : <Badge variant="secondary">{t.common.enabled}</Badge>,
    },
    { id: 'users', header: s.users, cell: (x) => <span className="tabular-nums">{x.max_users ? `${x.users} / ${x.max_users}` : x.users}</span> },
    { id: 'expires', header: s.expires, cell: (x) => <span className="text-muted-foreground">{x.expires_at ? formatTime(x.expires_at).slice(0, 10) : s.never}</span> },
    { id: 'remark', header: s.remark, cell: (x) => <span className="line-clamp-1 text-muted-foreground">{x.remark || '–'}</span>, defaultHidden: true },
    { id: 'created', header: t.common.created, cell: (x) => <span className="text-muted-foreground">{formatTime(x.created_at)}</span> },
    {
      id: 'actions',
      header: t.common.actions,
      fixed: true,
      className: 'w-36 text-right',
      cell: (x) => (
        <div className="flex justify-end">
          {can('system:tenant:export') && x.id !== 0 && (
            <Button variant="ghost" size="icon-sm" title={s.export} aria-label={s.export} onClick={() => exportTenant(x.id)}><Download /></Button>
          )}
          {can('system:tenant:edit') && (
            <Button variant="ghost" size="icon-sm" title={t.common.edit} aria-label={t.common.edit} onClick={() => setEditing({ tenant: x })}><Pencil /></Button>
          )}
          {can('system:tenant:destroy') && x.id !== 0 && (
            <DestroyTenantButton tenant={x} onDone={() => queryClient.invalidateQueries({ queryKey: ['tenants'] })} />
          )}
          {can('system:tenant:delete') && (
            <ConfirmButton title={fmt(s.deleteConfirm, { name: x.name })} description={s.deleteHint} disabled={x.users > 0} onConfirm={() => remove.mutate(x.id)} />
          )}
        </div>
      ),
    },
  ]
  return (
    <>
      <PageHeader title={s.title} description={s.description} />
      <Card>
        <CardContent>
          <DataTable
            id="tenants"
            columns={columns}
            rows={query.data?.list}
            rowKey={(x) => x.id}
            loading={query.isFetching}
            onRefresh={() => query.refetch()}
            pagination={paging.props(query.data?.total ?? 0)}
            filters={<SearchInput value={keyword} onChange={(k) => { paging.reset(); setKeyword(k) }} placeholder={t.common.search} />}
            actions={can('system:tenant:create') && <Button size="sm" onClick={() => setEditing({ tenant: null })}><Plus /> {s.new}</Button>}
          />
        </CardContent>
      </Card>
      {editing && <TenantDialog tenant={editing.tenant} onClose={() => setEditing(null)} />}
    </>
  )
}
