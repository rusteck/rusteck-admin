import { useMutation, useQueryClient } from '@tanstack/react-query'
import { Camera } from 'lucide-react'
import { useEffect, useRef } from 'react'
import { useNavigate } from 'react-router'
import { toast } from 'sonner'
import { Field, PageHeader, useForm } from '@/components/common'
import { RoleBadgeSkeleton, TextSkeleton } from '@/components/page-skeleton'
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { errorMessage, useMe } from '@/lib/queries'
import { useAuth } from '@/stores/auth'
import { useTabs } from '@/stores/tabs'

export default function ProfilePage() {
  const t = useT()
  const { data: me } = useMe()
  const navigate = useNavigate()
  const queryClient = useQueryClient()
  const profile = useForm({ nickname: '', email: '', phone: '', avatar: '' })
  const pwd = useForm({ old_password: '', new_password: '', confirm: '' })
  const resetProfile = profile.reset
  const avatarInput = useRef<HTMLInputElement>(null)
  const uploadAvatar = useMutation({
    mutationFn: (file: File) => api.upload<string>('/auth/avatar', [file]),
    onSuccess: (url) => {
      profile.set('avatar', url)
      toast.success(t.profile.avatarUpdated)
      queryClient.invalidateQueries({ queryKey: ['me'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })

  useEffect(() => {
    if (me) resetProfile({ nickname: me.nickname, email: me.email ?? '', phone: me.phone ?? '', avatar: me.avatar ?? '' })
  }, [me, resetProfile])

  const saveProfile = useMutation({
    mutationFn: () => api.put('/auth/profile', profile.value),
    onSuccess: () => {
      toast.success(t.profile.saved)
      queryClient.invalidateQueries({ queryKey: ['me'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const changePassword = useMutation({
    mutationFn: () => api.put('/auth/password', { old_password: pwd.value.old_password, new_password: pwd.value.new_password }),
    onSuccess: () => {
      // The server ended every session, this one included.
      toast.success(t.auth.passwordChangedRelogin)
      useAuth.getState().logout()
      useTabs.setState({ tabs: [] })
      queryClient.clear()
      navigate('/login', { replace: true })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })

  return (
    <>
      <PageHeader title={t.profile.title} description={me ? <span className="reveal">{fmt(t.profile.signedInAs, { name: me.username })}</span> : <TextSkeleton>{fmt(t.profile.signedInAs, { name: 'admin' })}</TextSkeleton>}>
        {me ? me.roles.map((r) => <Badge key={r.id} variant="secondary" className="reveal">{r.name}</Badge>) : <RoleBadgeSkeleton />}
      </PageHeader>
      <div className="grid gap-6 lg:grid-cols-2">
        <Card>
          <CardHeader>
            <CardTitle>{t.profile.details}</CardTitle>
            <CardDescription>{t.profile.detailsHint}</CardDescription>
          </CardHeader>
          <CardContent>
            <form className="grid gap-4" onSubmit={(e) => { e.preventDefault(); saveProfile.mutate() }}>
              <Field label={t.profile.nickname} htmlFor="nickname">
                <Input id="nickname" value={profile.value.nickname} onChange={(e) => profile.set('nickname', e.target.value)} required />
              </Field>
              <Field label={t.profile.email} htmlFor="email">
                <Input id="email" type="email" value={profile.value.email} onChange={(e) => profile.set('email', e.target.value)} />
              </Field>
              <Field label={t.profile.phone} htmlFor="phone">
                <Input id="phone" value={profile.value.phone} onChange={(e) => profile.set('phone', e.target.value)} />
              </Field>
              <Field label={t.profile.avatar} htmlFor="avatar">
                <div className="flex items-center gap-3">
                  <button
                    type="button"
                    className="group relative shrink-0 rounded-full"
                    onClick={() => avatarInput.current?.click()}
                    aria-label={t.profile.uploadAvatar}
                    title={t.profile.uploadAvatar}
                    disabled={uploadAvatar.isPending}
                  >
                    <Avatar className="size-14">
                      <AvatarImage src={profile.value.avatar || undefined} alt="" />
                      <AvatarFallback className="text-lg">{(me?.nickname || me?.username || '?').slice(0, 1).toUpperCase()}</AvatarFallback>
                    </Avatar>
                    <span className="absolute inset-0 grid place-items-center rounded-full bg-black/45 text-white opacity-0 transition group-hover:opacity-100">
                      <Camera className="size-5" />
                    </span>
                  </button>
                  <input
                    ref={avatarInput}
                    type="file"
                    accept="image/png,image/jpeg,image/gif,image/webp,image/avif"
                    hidden
                    onChange={(e) => {
                      const file = e.target.files?.[0]
                      if (file) uploadAvatar.mutate(file)
                      e.target.value = ''
                    }}
                  />
                  <Input id="avatar" placeholder="https://…" value={profile.value.avatar} onChange={(e) => profile.set('avatar', e.target.value)} />
                </div>
              </Field>
              <Button type="submit" className="justify-self-start" disabled={saveProfile.isPending}>{t.common.save}</Button>
            </form>
          </CardContent>
        </Card>
        <Card>
          <CardHeader>
            <CardTitle>{t.profile.password}</CardTitle>
            <CardDescription>{t.profile.passwordHint}</CardDescription>
          </CardHeader>
          <CardContent>
            <form
              className="grid gap-4"
              onSubmit={(e) => {
                e.preventDefault()
                if (pwd.value.new_password !== pwd.value.confirm) return toast.error(t.profile.mismatch)
                changePassword.mutate()
              }}
            >
              <Field label={t.profile.current} htmlFor="old">
                <Input id="old" type="password" autoComplete="current-password" value={pwd.value.old_password} onChange={(e) => pwd.set('old_password', e.target.value)} required />
              </Field>
              <Field label={t.profile.new} htmlFor="new">
                <Input id="new" type="password" autoComplete="new-password" minLength={6} value={pwd.value.new_password} onChange={(e) => pwd.set('new_password', e.target.value)} required />
              </Field>
              <Field label={t.profile.confirmNew} htmlFor="confirm">
                <Input id="confirm" type="password" autoComplete="new-password" value={pwd.value.confirm} onChange={(e) => pwd.set('confirm', e.target.value)} required />
              </Field>
              <Button type="submit" className="justify-self-start" disabled={changePassword.isPending}>{t.profile.change}</Button>
            </form>
          </CardContent>
        </Card>
      </div>
    </>
  )
}
