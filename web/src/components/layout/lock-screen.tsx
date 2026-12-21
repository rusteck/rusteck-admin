import { useMutation, useQuery } from '@tanstack/react-query'
import { ArrowRight, Lock, LogOut, RotateCw } from 'lucide-react'
import { useEffect, useState } from 'react'
import { toast } from 'sonner'
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { fmt, getT, useLocale, useT } from '@/i18n'
import { api, ApiError } from '@/lib/api'
import { useSignOut } from '@/lib/app-actions'
import { errorMessage, useMe } from '@/lib/queries'
import { unlockSession } from '@/lib/unlock'
import { useLock } from '@/stores/lock'

/** The current time, updated every few seconds. */
function useNow() {
  const [now, setNow] = useState(() => new Date())
  useEffect(() => {
    const timer = window.setInterval(() => setNow(new Date()), 5_000)
    return () => window.clearInterval(timer)
  }, [])
  return now
}

function Clock() {
  const locale = useLocale((s) => s.locale)
  const now = useNow()
  return (
    <div className="grid gap-1 text-center select-none">
      <time className="text-6xl font-semibold tracking-tight tabular-nums sm:text-7xl" dateTime={now.toISOString()}>
        {new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(now)}
      </time>
      <span className="text-sm text-muted-foreground">
        {new Intl.DateTimeFormat(locale, { weekday: 'long', month: 'long', day: 'numeric' }).format(now)}
      </span>
    </div>
  )
}

/**
 * Covers the app while the screen is locked (see stores/lock.ts). The app stays mounted under it,
 * blurred and inert, so open pages keep their state. The password is checked by signing in again
 * (lib/unlock.ts); too many wrong ones sign out.
 */
export default function LockScreen() {
  const t = useT()
  const { data: me } = useMe()
  const signOut = useSignOut()
  const [password, setPassword] = useState('')
  const [answer, setAnswer] = useState('')
  const [needCaptcha, setNeedCaptcha] = useState(false)
  const [error, setError] = useState('')
  const name = me?.nickname || me?.username || ''
  // The app under the overlay is inert, but its window-level shortcuts (⌘B, ⌘K, Alt+…) are not:
  // keep modified keys from reaching them. Their default actions (paste, select all) still work.
  useEffect(() => {
    const swallow = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey) e.stopImmediatePropagation()
    }
    window.addEventListener('keydown', swallow, { capture: true })
    return () => window.removeEventListener('keydown', swallow, { capture: true })
  }, [])
  const captcha = useQuery({
    queryKey: ['captcha', 'lock'],
    queryFn: () => api.get<{ id: string; image: string }>('/auth/captcha'),
    enabled: needCaptcha,
    gcTime: 0,
    staleTime: Infinity,
  })
  const leave = (message: string) => {
    toast.error(message)
    void signOut()
  }
  const unlock = useMutation({
    mutationFn: () =>
      unlockSession({
        username: me!.username,
        password,
        ...(needCaptcha && captcha.data ? { captcha_id: captcha.data.id, captcha: answer } : {}),
      }),
    onSuccess: () => useLock.getState().unlock(),
    onError: (e) => {
      setPassword('')
      // A captcha is single use: any failed attempt needs a fresh one.
      if (needCaptcha) {
        setAnswer('')
        void captcha.refetch()
      }
      if (!(e instanceof ApiError)) return setError(errorMessage(e))
      if (e.status === 428) {
        setNeedCaptcha(true)
        return setError(errorMessage(e))
      }
      // Locked out by the server, account disabled, or the session is gone: sign in again.
      if (e.status === 429 || e.status === 403 || e.status === 401) return leave(errorMessage(e))
      if (e.status === 400) {
        const left = useLock.getState().fail()
        return left ? setError(fmt(getT().lock.wrong, { n: left })) : leave(getT().lock.tooMany)
      }
      setError(errorMessage(e))
    },
  })

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="lock-title"
      className="fixed inset-0 z-[100] flex flex-col items-center justify-center gap-10 bg-background/70 p-6 backdrop-blur-2xl animate-in fade-in-0 duration-300 motion-reduce:animate-none"
    >
      <Clock />
      <div className="grid w-full max-w-xs justify-items-center gap-4">
        <Avatar className="size-20 shadow-sm ring-4 ring-background">
          {me?.avatar && <AvatarImage src={me.avatar} alt={name} />}
          <AvatarFallback className="bg-primary text-2xl text-primary-foreground">{name.slice(0, 1).toUpperCase()}</AvatarFallback>
        </Avatar>
        <div className="grid justify-items-center gap-1">
          <p className="text-lg font-medium">{name}</p>
          <h2 id="lock-title" className="flex items-center gap-1.5 text-sm text-muted-foreground">
            <Lock className="size-3.5" /> {t.lock.title}
          </h2>
        </div>
        <form
          className="grid w-full gap-2"
          onSubmit={(e) => {
            e.preventDefault()
            if (!password || !me || unlock.isPending) return
            setError('')
            unlock.mutate()
          }}
        >
          {/* Lets password managers fill the right account. */}
          <input type="text" name="username" autoComplete="username" value={me?.username ?? ''} readOnly hidden />
          <div className="flex gap-2">
            <Input
              type="password"
              autoFocus
              autoComplete="current-password"
              aria-label={t.lock.password}
              placeholder={t.lock.placeholder}
              value={password}
              aria-invalid={!!error || undefined}
              aria-describedby={error ? 'lock-error' : undefined}
              onChange={(e) => setPassword(e.target.value)}
              className="bg-background"
            />
            <Button type="submit" size="icon" disabled={!password || !me || unlock.isPending} aria-label={unlock.isPending ? t.lock.unlocking : t.lock.unlock} title={t.lock.unlock}>
              {unlock.isPending ? <RotateCw className="animate-spin" /> : <ArrowRight />}
            </Button>
          </div>
          {needCaptcha && (
            <div className="flex gap-2">
              <Input
                value={answer}
                onChange={(e) => setAnswer(e.target.value)}
                aria-label={t.auth.captcha}
                placeholder={t.auth.captchaPlaceholder}
                autoComplete="off"
                required
                className="flex-1 bg-background"
              />
              <button
                type="button"
                onClick={() => void captcha.refetch()}
                title={t.auth.refreshCaptcha}
                aria-label={t.auth.refreshCaptcha}
                className="relative h-9 w-28 shrink-0 overflow-hidden rounded-md border bg-white"
              >
                {captcha.data && <img src={captcha.data.image} alt={t.auth.captcha} className="size-full object-cover" />}
                {captcha.isFetching && <RotateCw className="absolute inset-0 m-auto size-4 animate-spin text-muted-foreground" />}
              </button>
            </div>
          )}
          <p id="lock-error" role="alert" className="min-h-5 text-center text-sm text-destructive">{error}</p>
        </form>
        <Button variant="ghost" size="sm" className="text-muted-foreground" onClick={() => void signOut()} title={t.lock.signOutHint}>
          <LogOut /> {t.lock.signOut}
        </Button>
      </div>
    </div>
  )
}
