import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useEffect } from 'react'
import { toast } from 'sonner'
import { Field, PageHeader, useForm } from '@/components/common'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { api } from '@/lib/api'
import { errorMessage, useMe } from '@/lib/queries'

export default function ProfilePage() {
  const { data: me } = useMe()
  const queryClient = useQueryClient()
  const profile = useForm({ nickname: '', email: '', phone: '', avatar: '' })
  const pwd = useForm({ old_password: '', new_password: '', confirm: '' })
  const resetProfile = profile.reset

  useEffect(() => {
    if (me) resetProfile({ nickname: me.nickname, email: me.email ?? '', phone: me.phone ?? '', avatar: me.avatar ?? '' })
  }, [me, resetProfile])

  const saveProfile = useMutation({
    mutationFn: () => api.put('/auth/profile', profile.value),
    onSuccess: () => {
      toast.success('Profile saved')
      queryClient.invalidateQueries({ queryKey: ['me'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const changePassword = useMutation({
    mutationFn: () => api.put('/auth/password', { old_password: pwd.value.old_password, new_password: pwd.value.new_password }),
    onSuccess: () => {
      toast.success('Password changed')
      pwd.reset({ old_password: '', new_password: '', confirm: '' })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })

  return (
    <>
      <PageHeader title="Profile" description={me ? `Signed in as ${me.username}` : undefined}>
        {me?.roles.map((r) => <Badge key={r.id} variant="secondary">{r.name}</Badge>)}
      </PageHeader>
      <div className="grid gap-6 lg:grid-cols-2">
        <Card>
          <CardHeader>
            <CardTitle>Details</CardTitle>
            <CardDescription>Shown to other administrators.</CardDescription>
          </CardHeader>
          <CardContent>
            <form className="grid gap-4" onSubmit={(e) => { e.preventDefault(); saveProfile.mutate() }}>
              <Field label="Nickname" htmlFor="nickname">
                <Input id="nickname" value={profile.value.nickname} onChange={(e) => profile.set('nickname', e.target.value)} required />
              </Field>
              <Field label="Email" htmlFor="email">
                <Input id="email" type="email" value={profile.value.email} onChange={(e) => profile.set('email', e.target.value)} />
              </Field>
              <Field label="Phone" htmlFor="phone">
                <Input id="phone" value={profile.value.phone} onChange={(e) => profile.set('phone', e.target.value)} />
              </Field>
              <Field label="Avatar URL" htmlFor="avatar">
                <Input id="avatar" value={profile.value.avatar} onChange={(e) => profile.set('avatar', e.target.value)} />
              </Field>
              <Button type="submit" className="justify-self-start" disabled={saveProfile.isPending}>Save</Button>
            </form>
          </CardContent>
        </Card>
        <Card>
          <CardHeader>
            <CardTitle>Password</CardTitle>
            <CardDescription>At least 6 characters.</CardDescription>
          </CardHeader>
          <CardContent>
            <form
              className="grid gap-4"
              onSubmit={(e) => {
                e.preventDefault()
                if (pwd.value.new_password !== pwd.value.confirm) return toast.error('The new passwords do not match')
                changePassword.mutate()
              }}
            >
              <Field label="Current password" htmlFor="old">
                <Input id="old" type="password" autoComplete="current-password" value={pwd.value.old_password} onChange={(e) => pwd.set('old_password', e.target.value)} required />
              </Field>
              <Field label="New password" htmlFor="new">
                <Input id="new" type="password" autoComplete="new-password" minLength={6} value={pwd.value.new_password} onChange={(e) => pwd.set('new_password', e.target.value)} required />
              </Field>
              <Field label="Confirm new password" htmlFor="confirm">
                <Input id="confirm" type="password" autoComplete="new-password" value={pwd.value.confirm} onChange={(e) => pwd.set('confirm', e.target.value)} required />
              </Field>
              <Button type="submit" className="justify-self-start" disabled={changePassword.isPending}>Change password</Button>
            </form>
          </CardContent>
        </Card>
      </div>
    </>
  )
}
