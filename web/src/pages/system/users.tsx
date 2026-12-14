import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { KeyRound, Pencil, Plus, Search } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { ConfirmButton, EmptyRow, Field, PageHeader, Pager, useForm } from '@/components/common'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Checkbox } from '@/components/ui/checkbox'
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Switch } from '@/components/ui/switch'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { api } from '@/lib/api'
import { errorMessage, formatTime, useMe } from '@/lib/queries'
import type { Page, Role, User } from '@/lib/types'

const PAGE_SIZE = 10

interface UserForm {
  username: string
  password: string
  nickname: string
  email: string
  phone: string
  enabled: boolean
  role_ids: number[]
}

const EMPTY: UserForm = { username: '', password: '', nickname: '', email: '', phone: '', enabled: true, role_ids: [] }

function UserDialog({ user, open, onOpenChange }: { user: User | null; open: boolean; onOpenChange: (open: boolean) => void }) {
  const queryClient = useQueryClient()
  const { data: roles = [] } = useQuery({ queryKey: ['roles'], queryFn: () => api.get<Role[]>('/roles'), enabled: open })
  const form = useForm<UserForm>(
    user
      ? { ...EMPTY, username: user.username, nickname: user.nickname, email: user.email ?? '', phone: user.phone ?? '', enabled: user.enabled, role_ids: user.roles.map((r) => r.id) }
      : EMPTY,
  )
  const save = useMutation({
    mutationFn: () => (user ? api.put(`/users/${user.id}`, form.value) : api.post('/users', form.value)),
    onSuccess: () => {
      toast.success(user ? 'User updated' : 'User created')
      queryClient.invalidateQueries({ queryKey: ['users'] })
      onOpenChange(false)
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const toggleRole = (id: number, on: boolean) =>
    form.set('role_ids', on ? [...form.value.role_ids, id] : form.value.role_ids.filter((r) => r !== id))

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{user ? `Edit ${user.username}` : 'New user'}</DialogTitle>
        </DialogHeader>
        <form id="user-form" className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
          <div className="grid grid-cols-2 gap-4">
            <Field label="Username" htmlFor="u-username">
              <Input id="u-username" value={form.value.username} disabled={!!user} onChange={(e) => form.set('username', e.target.value)} required />
            </Field>
            <Field label="Nickname" htmlFor="u-nickname">
              <Input id="u-nickname" value={form.value.nickname} onChange={(e) => form.set('nickname', e.target.value)} />
            </Field>
          </div>
          {!user && (
            <Field label="Password" htmlFor="u-password">
              <Input id="u-password" type="password" autoComplete="new-password" minLength={6} value={form.value.password} onChange={(e) => form.set('password', e.target.value)} required />
            </Field>
          )}
          <div className="grid grid-cols-2 gap-4">
            <Field label="Email" htmlFor="u-email">
              <Input id="u-email" type="email" value={form.value.email} onChange={(e) => form.set('email', e.target.value)} />
            </Field>
            <Field label="Phone" htmlFor="u-phone">
              <Input id="u-phone" value={form.value.phone} onChange={(e) => form.set('phone', e.target.value)} />
            </Field>
          </div>
          <Field label="Roles">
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
            Enabled
          </Label>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={() => onOpenChange(false)}>Cancel</Button>
          <Button type="submit" form="user-form" disabled={save.isPending}>Save</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function PasswordDialog({ user, onClose }: { user: User | null; onClose: () => void }) {
  const [password, setPassword] = useState('')
  const reset = useMutation({
    mutationFn: () => api.put(`/users/${user!.id}/password`, { password }),
    onSuccess: () => {
      toast.success('Password reset')
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Dialog open={!!user} onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-sm">
        <DialogHeader>
          <DialogTitle>Reset password for {user?.username}</DialogTitle>
        </DialogHeader>
        <form id="pwd-form" onSubmit={(e) => { e.preventDefault(); reset.mutate() }}>
          <Field label="New password" htmlFor="reset-pwd">
            <Input id="reset-pwd" type="password" autoComplete="new-password" minLength={6} value={password} onChange={(e) => setPassword(e.target.value)} required />
          </Field>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>Cancel</Button>
          <Button type="submit" form="pwd-form" disabled={reset.isPending}>Reset</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default function UsersPage() {
  const queryClient = useQueryClient()
  const { data: me } = useMe()
  const [page, setPage] = useState(1)
  const [keyword, setKeyword] = useState('')
  const [search, setSearch] = useState('')
  const [editing, setEditing] = useState<{ user: User | null; key: number } | null>(null)
  const [resetting, setResetting] = useState<User | null>(null)

  const { data, isLoading } = useQuery({
    queryKey: ['users', page, search],
    queryFn: () => api.get<Page<User>>('/users', { page, page_size: PAGE_SIZE, keyword: search }),
    placeholderData: keepPreviousData,
  })
  const remove = useMutation({
    mutationFn: (id: number) => api.del(`/users/${id}`),
    onSuccess: () => {
      toast.success('User deleted')
      queryClient.invalidateQueries({ queryKey: ['users'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })

  return (
    <>
      <PageHeader title="Users" description="Accounts and the roles they hold.">
        <form className="relative" onSubmit={(e) => { e.preventDefault(); setPage(1); setSearch(keyword) }}>
          <Search className="absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
          <Input className="w-56 pl-8" placeholder="Search name, email, phone" value={keyword} onChange={(e) => setKeyword(e.target.value)} />
        </form>
        <Button onClick={() => setEditing({ user: null, key: Date.now() })}>
          <Plus /> New user
        </Button>
      </PageHeader>
      <Card>
        <CardContent>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Username</TableHead>
                <TableHead>Nickname</TableHead>
                <TableHead>Roles</TableHead>
                <TableHead>Contact</TableHead>
                <TableHead>Status</TableHead>
                <TableHead>Created</TableHead>
                <TableHead className="w-28 text-right">Actions</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {!data?.list.length && <EmptyRow cols={7} loading={isLoading} />}
              {data?.list.map((u) => (
                <TableRow key={u.id}>
                  <TableCell className="font-medium">{u.username}</TableCell>
                  <TableCell>{u.nickname}</TableCell>
                  <TableCell className="space-x-1">
                    {u.roles.map((r) => <Badge key={r.id} variant="secondary">{r.name}</Badge>)}
                  </TableCell>
                  <TableCell className="text-muted-foreground">{[u.email, u.phone].filter(Boolean).join(' · ') || '–'}</TableCell>
                  <TableCell>
                    <Badge variant={u.enabled ? 'default' : 'outline'}>{u.enabled ? 'Enabled' : 'Disabled'}</Badge>
                  </TableCell>
                  <TableCell className="text-muted-foreground">{formatTime(u.created_at)}</TableCell>
                  <TableCell className="text-right">
                    <Button variant="ghost" size="icon-sm" aria-label="Edit" onClick={() => setEditing({ user: u, key: Date.now() })}>
                      <Pencil />
                    </Button>
                    <Button variant="ghost" size="icon-sm" aria-label="Reset password" onClick={() => setResetting(u)}>
                      <KeyRound />
                    </Button>
                    <ConfirmButton
                      title={`Delete ${u.username}?`}
                      description="This cannot be undone."
                      disabled={u.id === me?.id}
                      onConfirm={() => remove.mutate(u.id)}
                    />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
          {data && <Pager page={page} pageSize={PAGE_SIZE} total={data.total} onChange={setPage} />}
        </CardContent>
      </Card>
      {editing && (
        <UserDialog key={editing.key} user={editing.user} open onOpenChange={(open) => !open && setEditing(null)} />
      )}
      <PasswordDialog key={resetting?.id ?? 0} user={resetting} onClose={() => setResetting(null)} />
    </>
  )
}
