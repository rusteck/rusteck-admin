import { useMutation } from '@tanstack/react-query'
import { ArrowLeft, KeyRound, MailCheck } from 'lucide-react'
import { useState } from 'react'
import { Link, useNavigate } from 'react-router'
import { toast } from 'sonner'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { fmt, useT } from '@/i18n'
import { useDocumentTitle } from '@/lib/site'
import { api } from '@/lib/api'
import { errorMessage } from '@/lib/queries'

/** Password reset: an emailed six-digit code, then a new password. */
export function ForgotPage() {
  const t = useT()
  useDocumentTitle(t.forgot.title)
  const f = t.forgot
  const navigate = useNavigate()
  const [email, setEmail] = useState('')
  const [sent, setSent] = useState(false)
  const [code, setCode] = useState('')
  const [password, setPassword] = useState('')
  const [confirm, setConfirm] = useState('')

  const send = useMutation({
    mutationFn: () => api.post('/auth/forgot', { email }),
    onSuccess: () => setSent(true),
    onError: (e) => toast.error(errorMessage(e)),
  })
  const reset = useMutation({
    mutationFn: () => api.post('/auth/reset', { email, code, password }),
    onSuccess: () => {
      toast.success(f.done)
      navigate('/login', { replace: true })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })

  return (
    <div className="flex min-h-svh items-center justify-center bg-muted/40 p-6">
      <Card className="w-full max-w-sm">
        <CardHeader className="items-center text-center">
          <div className="mx-auto mb-2 flex size-10 items-center justify-center rounded-lg bg-primary text-primary-foreground">
            {sent ? <MailCheck className="size-5" /> : <KeyRound className="size-5" />}
          </div>
          <CardTitle className="text-xl">{f.title}</CardTitle>
          <CardDescription>{sent ? fmt(f.sentHint, { email }) : f.hint}</CardDescription>
        </CardHeader>
        <CardContent>
          {!sent ? (
            <form className="grid gap-4" onSubmit={(e) => { e.preventDefault(); send.mutate() }}>
              <div className="grid gap-2">
                <Label htmlFor="f-email">{f.email}</Label>
                <Input id="f-email" type="email" value={email} onChange={(e) => setEmail(e.target.value)} autoComplete="email" required autoFocus />
              </div>
              <Button type="submit" disabled={send.isPending}>{f.send}</Button>
            </form>
          ) : (
            <form
              className="grid gap-4"
              onSubmit={(e) => {
                e.preventDefault()
                if (password !== confirm) return void toast.error(t.setup.passwordMismatch)
                reset.mutate()
              }}
            >
              <div className="grid gap-2">
                <Label htmlFor="f-code">{f.code}</Label>
                <Input
                  id="f-code"
                  inputMode="numeric"
                  autoComplete="one-time-code"
                  maxLength={6}
                  value={code}
                  onChange={(e) => setCode(e.target.value.replace(/\D/g, ''))}
                  className="text-center font-mono text-lg tracking-[0.5em]"
                  required
                  autoFocus
                />
              </div>
              <div className="grid gap-2">
                <Label htmlFor="f-pass">{f.newPassword}</Label>
                <Input id="f-pass" type="password" minLength={6} value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="new-password" required />
              </div>
              <div className="grid gap-2">
                <Label htmlFor="f-confirm">{t.setup.confirm}</Label>
                <Input id="f-confirm" type="password" minLength={6} value={confirm} onChange={(e) => setConfirm(e.target.value)} autoComplete="new-password" required />
              </div>
              <Button type="submit" disabled={reset.isPending || code.length !== 6}>{f.reset}</Button>
              <Button type="button" variant="ghost" size="sm" disabled={send.isPending} onClick={() => send.mutate()}>{f.resend}</Button>
            </form>
          )}
          <Link to="/login" className="mt-4 flex items-center justify-center gap-1 text-xs text-muted-foreground hover:text-foreground">
            <ArrowLeft className="size-3" /> {f.back}
          </Link>
        </CardContent>
      </Card>
    </div>
  )
}
