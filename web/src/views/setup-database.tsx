import { useMutation, useQueryClient } from '@tanstack/react-query'
import { Check, Database, Hexagon, Loader2, PlugZap, ShieldCheck } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { Field } from '@/components/common'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Switch } from '@/components/ui/switch'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { errorMessage } from '@/lib/queries'

type Kind = 'sqlite' | 'postgres' | 'mysql'
const PORTS: Record<Kind, string> = { sqlite: '', postgres: '5432', mysql: '3306' }

interface Form { kind: Kind; host: string; port: string; user: string; password: string; name: string; path: string; create: boolean }

/** The connection URL the form describes. */
export function databaseUrl(f: Form): string {
  if (f.kind === 'sqlite') return `sqlite://${f.path.trim()}?mode=rwc`
  const auth = f.user ? `${encodeURIComponent(f.user)}${f.password ? `:${encodeURIComponent(f.password)}` : ''}@` : ''
  return `${f.kind}://${auth}${f.host.trim()}${f.port ? `:${f.port}` : ''}/${f.name.trim()}`
}

/** First step when the server has no database yet: pick one, test it, save it. */
export function DatabaseSetup({ token: initialToken, tokenRequired }: { token: string; tokenRequired: boolean }) {
  const t = useT()
  const s = t.setupDatabase
  const queryClient = useQueryClient()
  const [token, setToken] = useState(initialToken)
  const [form, setForm] = useState<Form>({ kind: 'postgres', host: 'localhost', port: '5432', user: 'rusteck', password: '', name: 'rusteck', path: 'data/rusteck.db', create: true })
  const set = <K extends keyof Form>(k: K, v: Form[K]) => setForm((f) => ({ ...f, [k]: v }))
  const [tested, setTested] = useState<string | null>(null)
  const body = () => ({ url: databaseUrl(form), create: form.create, token })
  const test = useMutation({
    mutationFn: () => api.post<{ backend: string; version: string }>('/setup/database/test', body()),
    onSuccess: (r) => setTested(`${r.backend} ${r.version}`),
    onError: (e) => { setTested(null); toast.error(errorMessage(e)) },
  })
  const [waiting, setWaiting] = useState(false)
  const save = useMutation({
    mutationFn: () => api.post('/setup/database', body()),
    onSuccess: async () => {
      setWaiting(true)
      // The server restarts on the new database; wait for it, then go on with the wizard.
      for (let i = 0; i < 120; i++) {
        await new Promise((r) => setTimeout(r, 1000))
        try {
          const st = await api.get<{ database_required: boolean }>('/setup')
          if (!st.database_required) break
        } catch {
          /* restarting */
        }
      }
      toast.success(s.saved)
      queryClient.invalidateQueries()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const change = <K extends keyof Form>(k: K, v: Form[K]) => { set(k, v); setTested(null) }
  return (
    <div className="flex min-h-svh items-center justify-center bg-muted/40 p-6">
      <div className="grid w-full max-w-xl gap-6">
        <div className="flex items-center justify-center gap-2 text-lg font-semibold">
          <span className="grid size-9 place-items-center rounded-lg bg-primary text-primary-foreground"><Hexagon className="size-5" /></span>
          {t.setup.title}
        </div>
        <Card>
          <form className="contents" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
            <CardHeader>
              <CardTitle className="flex items-center gap-2"><Database className="size-5" /> {s.title}</CardTitle>
              <CardDescription>{s.description}</CardDescription>
            </CardHeader>
            <CardContent className="grid gap-4">
              {tokenRequired && (
                <div className="grid gap-2">
                  <Field label={t.setup.token} htmlFor="db-token">
                    <Input id="db-token" className="font-mono" autoComplete="off" value={token} onChange={(e) => setToken(e.target.value)} required />
                  </Field>
                  <p className="flex gap-1.5 text-xs text-muted-foreground"><ShieldCheck className="mt-px size-3.5 shrink-0" /> {t.setup.tokenHint}</p>
                </div>
              )}
              <ToggleGroup value={[form.kind]} onValueChange={(v) => { const k = (v[0] ?? form.kind) as Kind; change('kind', k); set('port', PORTS[k]) }} variant="outline" className="w-full">
                {(['postgres', 'mysql', 'sqlite'] as Kind[]).map((k) => (
                  <ToggleGroupItem key={k} value={k} className="flex-1">{s.kinds[k]}</ToggleGroupItem>
                ))}
              </ToggleGroup>
              {form.kind === 'sqlite' ? (
                <Field label={s.path} htmlFor="db-path">
                  <Input id="db-path" className="font-mono" value={form.path} onChange={(e) => change('path', e.target.value)} required />
                  <p className="text-xs text-muted-foreground">{s.pathHint}</p>
                </Field>
              ) : (
                <div className="grid gap-4 sm:grid-cols-[1fr_7rem]">
                  <Field label={s.host} htmlFor="db-host"><Input id="db-host" value={form.host} onChange={(e) => change('host', e.target.value)} required /></Field>
                  <Field label={s.port} htmlFor="db-port"><Input id="db-port" inputMode="numeric" value={form.port} onChange={(e) => change('port', e.target.value.replace(/\D/g, ''))} /></Field>
                  <Field label={s.user} htmlFor="db-user"><Input id="db-user" autoComplete="off" value={form.user} onChange={(e) => change('user', e.target.value)} /></Field>
                  <Field label={s.password} htmlFor="db-pass"><Input id="db-pass" type="password" autoComplete="new-password" value={form.password} onChange={(e) => change('password', e.target.value)} /></Field>
                  <Field label={s.name} htmlFor="db-name"><Input id="db-name" className="font-mono" value={form.name} onChange={(e) => change('name', e.target.value)} required pattern="[A-Za-z0-9_]+" /></Field>
                  <Label className="mt-6 font-normal sm:col-span-1">
                    <Switch checked={form.create} onCheckedChange={(v) => set('create', v)} />
                    {s.create}
                  </Label>
                </div>
              )}
              <p className="truncate rounded-md bg-muted px-2 py-1.5 font-mono text-xs text-muted-foreground" title={s.urlHint}>
                {databaseUrl({ ...form, password: form.password ? '••••' : '' })}
              </p>
              {tested && <p className="flex items-center gap-1.5 text-sm text-emerald-600 dark:text-emerald-400"><Check className="size-4" /> {fmt(s.connected, { server: tested })}</p>}
              <p className="text-xs text-muted-foreground">{s.savedWhere}</p>
            </CardContent>
            <CardFooter className="justify-between gap-2">
              <Button type="button" variant="outline" disabled={test.isPending} onClick={() => test.mutate()}>
                {test.isPending ? <Loader2 className="animate-spin" /> : <PlugZap />} {s.test}
              </Button>
              <Button type="submit" disabled={save.isPending || waiting}>
                {(save.isPending || waiting) && <Loader2 className="animate-spin" />} {waiting ? s.starting : s.save}
              </Button>
            </CardFooter>
          </form>
        </Card>
      </div>
    </div>
  )
}
