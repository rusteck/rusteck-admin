import { useMutation, useQuery } from '@tanstack/react-query'
import { Hexagon, RotateCw } from 'lucide-react'
import { useState } from 'react'
import { Link, Navigate, useNavigate, useSearchParams } from 'react-router'
import { toast } from 'sonner'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { useT } from '@/i18n'
import { api, ApiError } from '@/lib/api'
import { errorMessage } from '@/lib/queries'
import { useSite, useDocumentTitle } from '@/lib/site'
import { useAuth } from '@/stores/auth'
import { useSetupStatus } from '@/lib/setup'
import { REDIRECT_PARAM, safeRedirect } from '@/lib/redirect'

type DemoAccount = { username: string; password: string }

const DEV_ACCOUNTS: DemoAccount[] = [
  { username: 'admin', password: '123456' },
  { username: 'demo', password: '123456' },
]

export function LoginPage() {
  const t = useT()
  const { token, setToken } = useAuth()
  const navigate = useNavigate()
  const site = useSite()
  useDocumentTitle(t.auth.signIn)
  // Where the user was when the session ended (only paths inside the app; see safeRedirect).
  const [params] = useSearchParams()
  const back = safeRedirect(params.get(REDIRECT_PARAM)) ?? '/'
  const [username, setUsername] = useState('')
  const [password, setPassword] = useState('')
  const [answer, setAnswer] = useState('')
  // Shown when the server always wants one, or once it answered 428 (after failed logins).
  const [needCaptcha, setNeedCaptcha] = useState(false)
  const { data: options } = useQuery({
    queryKey: ['login-options'],
    queryFn: () =>
      api.get<{ captcha_always: boolean; password_reset: boolean; demo: boolean; demo_accounts?: DemoAccount[] }>('/auth/options'),
  })
  // A public demo (DEMO_MODE) lists the accounts the server publishes (DEMO_ACCOUNTS); the dev
  // server falls back to the seeded defaults.
  const demoAccounts = options?.demo_accounts?.length
    ? options.demo_accounts
    : import.meta.env.MODE === 'development' ? DEV_ACCOUNTS : []
  const showCaptcha = needCaptcha || !!options?.captcha_always
  const captcha = useQuery({
    queryKey: ['captcha'],
    queryFn: () => api.get<{ id: string; image: string }>('/auth/captcha'),
    enabled: showCaptcha,
    gcTime: 0,
    staleTime: Infinity,
  })
  const login = useMutation({
    mutationFn: () =>
      api.post<{ token: string }>('/auth/login', {
        username,
        password,
        ...(showCaptcha && captcha.data ? { captcha_id: captcha.data.id, captcha: answer } : {}),
      }),
    onSuccess: (data) => {
      setToken(data.token)
      navigate(back, { replace: true })
    },
    onError: (e) => {
      toast.error(errorMessage(e))
      if (e instanceof ApiError && e.status === 428) setNeedCaptcha(true)
      // A captcha is single use: any failed attempt needs a fresh one.
      if (showCaptcha || (e instanceof ApiError && e.status === 428)) {
        setAnswer('')
        captcha.refetch()
      }
    },
  })

  const setup = useSetupStatus()
  if (setup.data?.required) return <Navigate to="/setup" replace />
  if (token) return <Navigate to={back} replace />

  return (
    <div className="flex min-h-svh items-center justify-center bg-muted/40 p-6">
      <Card className="w-full max-w-sm">
        <CardHeader className="items-center text-center">
          <div className="mx-auto mb-2 flex size-10 items-center justify-center rounded-lg bg-primary text-primary-foreground">
            <Hexagon className="size-5" />
          </div>
          <CardTitle className="text-xl">{site.name} {t.auth.admin}</CardTitle>
          <CardDescription>{t.auth.subtitle}</CardDescription>
        </CardHeader>
        <CardContent>
          <form
            className="grid gap-4"
            onSubmit={(e) => {
              e.preventDefault()
              login.mutate()
            }}
          >
            <div className="grid gap-2">
              <Label htmlFor="username">{t.auth.username}</Label>
              <Input id="username" value={username} onChange={(e) => setUsername(e.target.value)} autoComplete="username" required />
            </div>
            <div className="grid gap-2">
              <div className="flex items-center justify-between">
                <Label htmlFor="password">{t.auth.password}</Label>
                {options?.password_reset && (
                  <Link to="/forgot" className="text-xs text-muted-foreground underline-offset-4 hover:text-foreground hover:underline">
                    {t.auth.forgot}
                  </Link>
                )}
              </div>
              <Input id="password" type="password" value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="current-password" required />
            </div>
            {showCaptcha && (
              <div className="grid gap-2">
                <Label htmlFor="captcha">{t.auth.captcha}</Label>
                <div className="flex gap-2">
                  <Input id="captcha" value={answer} onChange={(e) => setAnswer(e.target.value)} placeholder={t.auth.captchaPlaceholder} autoComplete="off" required className="flex-1" />
                  <button
                    type="button"
                    onClick={() => captcha.refetch()}
                    title={t.auth.refreshCaptcha}
                    aria-label={t.auth.refreshCaptcha}
                    className="relative h-9 w-28 shrink-0 overflow-hidden rounded-md border bg-white"
                  >
                    {captcha.data && <img src={captcha.data.image} alt={t.auth.captcha} className="size-full object-cover" />}
                    {captcha.isFetching && <RotateCw className="absolute inset-0 m-auto size-4 animate-spin text-muted-foreground" />}
                  </button>
                </div>
              </div>
            )}
            <Button type="submit" disabled={login.isPending}>
              {login.isPending ? t.auth.signingIn : t.auth.signIn}
            </Button>
            {demoAccounts.length > 0 && (
              <div className="flex flex-wrap items-center justify-center gap-x-2 text-center text-xs text-muted-foreground">
                <span>{t.auth.demoHint}</span>
                {demoAccounts.map((a) => (
                  <button
                    key={a.username}
                    type="button"
                    className="font-mono hover:text-foreground"
                    onClick={() => { setUsername(a.username); setPassword(a.password) }}
                  >
                    {a.username} / {a.password}
                  </button>
                ))}
              </div>
            )}
          </form>
        </CardContent>
      </Card>
    </div>
  )
}
