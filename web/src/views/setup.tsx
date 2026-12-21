import { useMutation, useQueryClient } from '@tanstack/react-query'
import { ArrowLeft, ArrowRight, Check, Database, Hexagon, KeyRound, Package, ShieldCheck, Sparkles, Type } from 'lucide-react'
import { useState } from 'react'
import { Navigate, useNavigate, useSearchParams } from 'react-router'
import { toast } from 'sonner'
import { Field } from '@/components/common'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Skeleton } from '@/components/ui/skeleton'
import { Switch } from '@/components/ui/switch'
import { useT } from '@/i18n'
import { useDocumentTitle } from '@/lib/site'
import { api, ApiError } from '@/lib/api'
import { errorMessage } from '@/lib/queries'
import { useSetupStatus } from '@/lib/setup'
import { cn } from '@/lib/utils'
import { useAuth } from '@/stores/auth'
import { DatabaseSetup } from '@/views/setup-database'

const STEPS = [
  { key: 'welcome', icon: Sparkles },
  { key: 'site', icon: Type },
  { key: 'admin', icon: KeyRound },
  { key: 'data', icon: Package },
] as const

/** 0–4: length and mix of character classes. */
function strength(p: string) {
  if (!p) return 0
  const classes = [/[a-z]/, /[A-Z]/, /\d/, /[^a-zA-Z\d]/].filter((r) => r.test(p)).length
  return Math.min(4, (p.length >= 8 ? 1 : 0) + (p.length >= 12 ? 1 : 0) + (classes >= 2 ? 1 : 0) + (classes >= 3 ? 1 : 0))
}

export function SetupPage() {
  const t = useT()
  useDocumentTitle(t.setup.title)
  const s = t.setup
  const navigate = useNavigate()
  const queryClient = useQueryClient()
  const setToken = useAuth((x) => x.setToken)
  const { data: status, isLoading } = useSetupStatus()
  const [params] = useSearchParams()
  const [step, setStep] = useState(0)
  const [form, setForm] = useState({ token: params.get('token') ?? '', site_name: 'rusteck', username: 'admin', nickname: 'Administrator', email: '', password: '', confirm: '', keep_demo: false, demo_password: '' })
  const set = <K extends keyof typeof form>(k: K, v: (typeof form)[K]) => setForm((f) => ({ ...f, [k]: v }))

  const finish = useMutation({
    mutationFn: async () => {
      const { confirm: _, demo_password, ...rest } = form
      await api.post('/setup', { ...rest, demo_password: form.keep_demo ? demo_password : null })
      return api.post<{ token: string }>('/auth/login', { username: form.username, password: form.password })
    },
    onSuccess: ({ token }) => {
      setToken(token)
      queryClient.clear()
      toast.success(s.done)
      navigate('/', { replace: true })
    },
    onError: (e) => {
      toast.error(errorMessage(e))
      if (e instanceof ApiError && e.status === 403) setStep(0)
    },
  })

  if (isLoading) return <div className="grid min-h-svh place-items-center"><Skeleton className="h-96 w-full max-w-xl" /></div>
  if (!status?.required) return <Navigate to="/login" replace />
  if (status.database_required) return <DatabaseSetup token={form.token} tokenRequired={status.token_required} />

  const score = strength(form.password)
  const errors: Record<number, string | null> = {
    0: status.token_required && !form.token.trim() ? s.tokenRequired : null,
    1: form.site_name.trim() ? null : s.siteRequired,
    2: form.username.trim().length < 3
      ? s.usernameShort
      : [...form.password].length < 8
        ? s.passwordShort
        : form.password !== form.confirm
          ? s.passwordMismatch
          : null,
    3: form.keep_demo && [...form.demo_password].length < 8 ? s.demoPasswordShort : null,
  }
  const last = step === STEPS.length - 1
  const next = () => {
    const error = errors[step]
    if (error) return toast.error(error)
    if (last) finish.mutate()
    else setStep(step + 1)
  }

  return (
    <div className="flex min-h-svh items-center justify-center bg-muted/40 p-6">
      <div className="grid w-full max-w-xl gap-6">
        <div className="flex items-center justify-center gap-2 text-lg font-semibold">
          <span className="grid size-9 place-items-center rounded-lg bg-primary text-primary-foreground"><Hexagon className="size-5" /></span>
          {s.title}
        </div>
        <ol className="grid grid-cols-4 gap-2" aria-label={s.title}>
          {STEPS.map(({ key, icon: Icon }, i) => (
            <li key={key} aria-current={i === step ? 'step' : undefined} className="grid justify-items-center gap-1.5 text-center">
              <span
                className={cn(
                  'grid size-8 place-items-center rounded-full border text-xs transition',
                  i < step && 'border-primary bg-primary text-primary-foreground',
                  i === step && 'border-primary text-primary ring-4 ring-primary/15',
                  i > step && 'text-muted-foreground',
                )}
              >
                {i < step ? <Check className="size-4" /> : <Icon className="size-4" />}
              </span>
              <span className={cn('text-xs', i === step ? 'font-medium' : 'text-muted-foreground')}>{s.steps[key]}</span>
            </li>
          ))}
        </ol>
        <Card>
          <form onSubmit={(e) => { e.preventDefault(); next() }} className="contents">
            {step === 0 && (
              <>
                <CardHeader>
                  <CardTitle>{s.welcome}</CardTitle>
                  <CardDescription>{s.welcomeText}</CardDescription>
                </CardHeader>
                <CardContent className="grid gap-2 text-sm">
                  <div className="flex items-center justify-between rounded-md border px-3 py-2">
                    <span className="flex items-center gap-2 text-muted-foreground"><Database className="size-4" /> {s.database}</span>
                    <span className="flex items-center gap-1.5 font-medium"><Check className="size-4 text-emerald-600" /> {status.database}</span>
                  </div>
                  <div className="flex items-center justify-between rounded-md border px-3 py-2">
                    <span className="flex items-center gap-2 text-muted-foreground"><Package className="size-4" /> {s.version}</span>
                    <span className="font-mono font-medium">v{status.version}</span>
                  </div>
                  <p className="text-xs text-muted-foreground">{s.databaseHint}</p>
                  {status.token_required && (
                    <div className="mt-2 grid gap-2">
                      <Field label={s.token} htmlFor="s-token">
                        <Input id="s-token" className="font-mono" autoComplete="off" value={form.token} onChange={(e) => set('token', e.target.value)} />
                      </Field>
                      <p className="flex gap-1.5 text-xs text-muted-foreground"><ShieldCheck className="mt-px size-3.5 shrink-0" /> {s.tokenHint}</p>
                    </div>
                  )}
                </CardContent>
              </>
            )}
            {step === 1 && (
              <>
                <CardHeader>
                  <CardTitle>{s.steps.site}</CardTitle>
                  <CardDescription>{s.siteText}</CardDescription>
                </CardHeader>
                <CardContent>
                  <Field label={s.siteName} htmlFor="s-site">
                    <Input id="s-site" autoFocus value={form.site_name} onChange={(e) => set('site_name', e.target.value)} />
                  </Field>
                </CardContent>
              </>
            )}
            {step === 2 && (
              <>
                <CardHeader>
                  <CardTitle>{s.steps.admin}</CardTitle>
                  <CardDescription>{s.adminText}</CardDescription>
                </CardHeader>
                <CardContent className="grid gap-4 sm:grid-cols-2">
                  <Field label={t.auth.username} htmlFor="s-user">
                    <Input id="s-user" autoComplete="username" value={form.username} onChange={(e) => set('username', e.target.value)} />
                  </Field>
                  <Field label={s.nickname} htmlFor="s-nick">
                    <Input id="s-nick" value={form.nickname} onChange={(e) => set('nickname', e.target.value)} />
                  </Field>
                  <div className="sm:col-span-2">
                    <Field label={s.email} htmlFor="s-email">
                      <Input id="s-email" type="email" value={form.email} onChange={(e) => set('email', e.target.value)} />
                    </Field>
                  </div>
                  <Field label={t.auth.password} htmlFor="s-pass">
                    <Input id="s-pass" type="password" autoComplete="new-password" value={form.password} onChange={(e) => set('password', e.target.value)} />
                    <div className="flex gap-1" aria-label={s.strength}>
                      {[1, 2, 3, 4].map((n) => (
                        <span key={n} className={cn('h-1 flex-1 rounded-full bg-muted', score >= n && (score <= 1 ? 'bg-red-500' : score <= 2 ? 'bg-amber-500' : 'bg-emerald-500'))} />
                      ))}
                    </div>
                  </Field>
                  <Field label={s.confirm} htmlFor="s-confirm">
                    <Input id="s-confirm" type="password" autoComplete="new-password" value={form.confirm} onChange={(e) => set('confirm', e.target.value)} />
                  </Field>
                  <p className="text-xs text-muted-foreground sm:col-span-2">{s.passwordHint}</p>
                </CardContent>
              </>
            )}
            {step === 3 && (
              <>
                <CardHeader>
                  <CardTitle>{s.steps.data}</CardTitle>
                  <CardDescription>{s.dataText}</CardDescription>
                </CardHeader>
                <CardContent className="grid gap-4">
                  <Label className="items-start gap-3 rounded-md border p-3 font-normal">
                    <Switch checked={form.keep_demo} onCheckedChange={(on) => set('keep_demo', on)} />
                    <span className="grid gap-0.5">
                      <span className="font-medium">{s.keepDemo}</span>
                      <span className="text-xs text-muted-foreground">{s.keepDemoHint}</span>
                    </span>
                  </Label>
                  {form.keep_demo && (
                    <Field label={s.demoPassword} htmlFor="s-demo-pass">
                      <Input id="s-demo-pass" type="password" autoComplete="new-password" minLength={8} value={form.demo_password} onChange={(e) => set('demo_password', e.target.value)} />
                      <p className="text-xs text-muted-foreground">{s.demoPasswordHint}</p>
                    </Field>
                  )}
                  <dl className="grid grid-cols-[auto_1fr] gap-x-6 gap-y-1.5 rounded-md bg-muted/50 p-3 text-sm">
                    <dt className="text-muted-foreground">{s.siteName}</dt><dd>{form.site_name}</dd>
                    <dt className="text-muted-foreground">{t.auth.username}</dt><dd className="font-mono">{form.username}</dd>
                    <dt className="text-muted-foreground">{s.nickname}</dt><dd>{form.nickname || form.username}</dd>
                  </dl>
                </CardContent>
              </>
            )}
            <CardFooter className="justify-between">
              <Button type="button" variant="ghost" disabled={step === 0 || finish.isPending} onClick={() => setStep(step - 1)}><ArrowLeft /> {s.back}</Button>
              <Button type="submit" disabled={finish.isPending}>
                {last ? <><Check /> {s.finish}</> : <>{s.next} <ArrowRight /></>}
              </Button>
            </CardFooter>
          </form>
        </Card>
      </div>
    </div>
  )
}
