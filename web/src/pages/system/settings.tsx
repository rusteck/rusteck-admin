import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { ArrowRightLeft, CircleCheck, CircleDashed, Clock, Download, FileUp, HardDriveUpload, Mail, Save, Send, ShieldCheck } from 'lucide-react'
import { useRef, useState } from 'react'
import { toast } from 'sonner'
import { Field, PageHeader } from '@/components/common'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Checkbox } from '@/components/ui/checkbox'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { SettingsSkeleton } from '@/components/page-skeleton'
import { Switch } from '@/components/ui/switch'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { usePermission } from '@/lib/permission'
import { errorMessage } from '@/lib/queries'

interface SystemConfig {
  captcha_after_failures: number
  max_login_failures: number
  lockout_minutes: number
  single_login: boolean
  session_hours: number
  upload_max_mb: number
}

type CaptchaMode = 'always' | 'after' | 'never'

interface MailStatus {
  configured: boolean
  host: string | null
  from: string | null
}

const PARTS = ['menus', 'dicts', 'params'] as const
type Part = (typeof PARTS)[number]

interface Counts {
  created: number
  updated: number
  unchanged: number
  skipped: number
}

type Report = Record<'menus' | 'dicts' | 'dict_items' | 'params', Counts> & { dry_run: boolean }

/** Moves menus, dictionaries and parameters between environments as one JSON file. */
function BundleCard() {
  const t = useT()
  const s = t.sysConfig
  const queryClient = useQueryClient()
  const can = usePermission()
  const [parts, setParts] = useState<Set<Part>>(new Set(PARTS))
  const [pending, setPending] = useState<{ name: string; bundle: unknown; report: Report } | null>(null)
  const file = useRef<HTMLInputElement>(null)
  const preview = useMutation({
    mutationFn: async (f: File) => {
      let bundle: unknown
      try {
        bundle = JSON.parse(await f.text())
      } catch {
        throw new Error(s.bundleBad)
      }
      const report = await api.post<Report>('/system/bundle?dry_run=true', bundle)
      return { name: f.name, bundle, report }
    },
    onSuccess: setPending,
    onError: (e) => toast.error(errorMessage(e)),
  })
  const apply = useMutation({
    mutationFn: (bundle: unknown) => api.post<Report>('/system/bundle', bundle),
    onSuccess: () => {
      toast.success(s.bundleImported)
      setPending(null)
      queryClient.invalidateQueries()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const rows = [
    ['menus', s.parts.menus],
    ['dicts', s.parts.dicts],
    ['dict_items', s.parts.dictItems],
    ['params', s.parts.params],
  ] as const
  const changes = pending ? rows.reduce((n, [k]) => n + pending.report[k].created + pending.report[k].updated, 0) : 0
  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2"><ArrowRightLeft className="size-4 text-muted-foreground" /> {s.bundle}</CardTitle>
        <CardDescription>{s.bundleHint}</CardDescription>
      </CardHeader>
      <CardContent className="grid gap-4">
        <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
          {PARTS.map((p) => (
            <Label key={p} className="font-normal">
              <Checkbox
                checked={parts.has(p)}
                onCheckedChange={(on) => setParts((cur) => { const next = new Set(cur); if (on) next.add(p); else next.delete(p); return next })}
              />
              {s.parts[p]}
            </Label>
          ))}
        </div>
        <div className="flex flex-wrap gap-2">
          <Button
            type="button"
            variant="outline"
            disabled={parts.size === 0}
            onClick={() => api.download('/system/bundle', { parts: [...parts].join(',') }).catch((e) => toast.error(errorMessage(e)))}
          >
            <Download /> {s.bundleExport}
          </Button>
          {can('system:config:edit') && (
            <>
              <input ref={file} type="file" accept="application/json,.json" hidden onChange={(e) => { const f = e.target.files?.[0]; if (f) preview.mutate(f); e.target.value = '' }} />
              <Button type="button" variant="outline" disabled={preview.isPending} onClick={() => file.current?.click()}>
                <FileUp /> {s.bundleImport}
              </Button>
            </>
          )}
        </div>
        {pending && (
          <div className="grid gap-3 rounded-md border p-3">
            <p className="truncate text-sm">{fmt(s.bundlePreview, { name: pending.name })}</p>
            <table className="w-full text-sm tabular-nums [&_td]:py-1 [&_th]:py-1 [&_th]:font-normal [&_th]:text-muted-foreground">
              <thead>
                <tr><th className="text-left" /><th className="text-right">{s.created}</th><th className="text-right">{s.updated}</th><th className="text-right">{s.unchanged}</th><th className="text-right">{s.skipped}</th></tr>
              </thead>
              <tbody>
                {rows.map(([k, label]) => (
                  <tr key={k} className="border-t">
                    <td>{label}</td>
                    <td className="text-right">{pending.report[k].created || '–'}</td>
                    <td className="text-right">{pending.report[k].updated || '–'}</td>
                    <td className="text-right text-muted-foreground">{pending.report[k].unchanged || '–'}</td>
                    <td className="text-right text-muted-foreground">{pending.report[k].skipped || '–'}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <div className="flex justify-end gap-2">
              <Button type="button" variant="ghost" size="sm" onClick={() => setPending(null)}>{t.common.cancel}</Button>
              <Button type="button" size="sm" disabled={changes === 0 || apply.isPending} onClick={() => apply.mutate(pending.bundle)}>
                {changes === 0 ? s.bundleNothing : fmt(s.bundleApply, { count: changes })}
              </Button>
            </div>
          </div>
        )}
      </CardContent>
    </Card>
  )
}

/** Mail comes from SMTP_* variables; this shows where it goes and sends a test. */
function MailCard() {
  const t = useT()
  const s = t.sysConfig
  const [to, setTo] = useState('')
  const { data } = useQuery({ queryKey: ['system-mail'], queryFn: () => api.get<MailStatus>('/system/mail') })
  const test = useMutation({
    mutationFn: () => api.post('/system/mail/test', { to }),
    onSuccess: () => toast.success(fmt(s.mailSent, { to })),
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2"><Mail className="size-4 text-muted-foreground" /> {s.mail}</CardTitle>
        <CardDescription>{s.mailHint}</CardDescription>
      </CardHeader>
      <CardContent className="grid gap-4">
        {data?.configured ? (
          <>
            <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1.5 text-sm">
              <dt className="text-muted-foreground">{s.mailStatus}</dt>
              <dd className="flex items-center gap-1.5 text-emerald-600 dark:text-emerald-400"><CircleCheck className="size-3.5" /> {s.mailOn}</dd>
              <dt className="text-muted-foreground">SMTP</dt>
              <dd className="truncate font-mono text-xs leading-5">{data.host}</dd>
              <dt className="text-muted-foreground">{s.mailFrom}</dt>
              <dd className="truncate font-mono text-xs leading-5">{data.from}</dd>
            </dl>
            <div className="flex gap-2">
              <Input type="email" placeholder={s.mailTo} value={to} onChange={(e) => setTo(e.target.value)} aria-label={s.mailTo} />
              <Button type="button" variant="outline" disabled={!to.includes('@') || test.isPending} onClick={() => test.mutate()}>
                <Send /> {s.mailTest}
              </Button>
            </div>
          </>
        ) : (
          <div className="flex items-start gap-2 rounded-md border border-dashed p-3 text-sm text-muted-foreground">
            <CircleDashed className="mt-0.5 size-4 shrink-0" />
            <p>{s.mailOff}</p>
          </div>
        )}
      </CardContent>
    </Card>
  )
}

function NumberField({ id, label, hint, value, onChange, min, max, unit, disabled }: {
  id: string
  label: string
  hint?: string
  value: number
  onChange: (n: number) => void
  min: number
  max: number
  unit?: string
  disabled?: boolean
}) {
  return (
    <Field label={label} htmlFor={id}>
      <div className="flex items-center gap-2">
        <Input id={id} type="number" min={min} max={max} className="w-28 tabular-nums" value={value} disabled={disabled} onChange={(e) => onChange(Number(e.target.value))} />
        {unit && <span className="text-sm text-muted-foreground">{unit}</span>}
      </div>
      {hint && <p className="text-xs text-muted-foreground">{hint}</p>}
    </Field>
  )
}

export default function SettingsPage() {
  const t = useT()
  const s = t.sysConfig
  const can = usePermission()
  const editable = can('system:config:edit')
  const queryClient = useQueryClient()
  const { data } = useQuery({ queryKey: ['system-config'], queryFn: () => api.get<SystemConfig>('/system/config') })
  // Unsaved edits; `null` shows what the server has.
  const [draft, setDraft] = useState<SystemConfig | null>(null)
  const form = draft ?? data
  const save = useMutation({
    mutationFn: (c: SystemConfig) => api.put('/system/config', c),
    onSuccess: () => {
      toast.success(s.saved)
      setDraft(null)
      queryClient.invalidateQueries({ queryKey: ['system-config'] })
      queryClient.invalidateQueries({ queryKey: ['login-options'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })

  if (!form) return <><PageHeader title={s.title} description={s.description} /><SettingsSkeleton /></>
  const set = <K extends keyof SystemConfig>(k: K, v: SystemConfig[K]) => setDraft({ ...form, [k]: v })
  const mode: CaptchaMode = form.captcha_after_failures < 0 ? 'never' : form.captcha_after_failures === 0 ? 'always' : 'after'
  const dirty = draft !== null && JSON.stringify(draft) !== JSON.stringify(data)

  return (
    <form onSubmit={(e) => { e.preventDefault(); save.mutate(form) }}>
      <PageHeader title={s.title} description={s.description}>
        {editable && (
          <div className="flex gap-2">
            <Button type="button" variant="outline" disabled={!dirty} onClick={() => setDraft(null)}>{t.common.reset}</Button>
            <Button type="submit" disabled={!dirty || save.isPending}><Save /> {t.common.save}</Button>
          </div>
        )}
      </PageHeader>
      <fieldset disabled={!editable} className="reveal grid gap-4 lg:grid-cols-2">
        <Card className="lg:row-span-2">
          <CardHeader>
            <CardTitle className="flex items-center gap-2"><ShieldCheck className="size-4 text-muted-foreground" /> {s.loginSecurity}</CardTitle>
            <CardDescription>{s.loginSecurityHint}</CardDescription>
          </CardHeader>
          <CardContent className="grid gap-5">
            <div className="grid gap-2">
              <Label>{s.captcha}</Label>
              <ToggleGroup
                variant="outline"
                value={[mode]}
                onValueChange={(v) => {
                  const next = v[0] as CaptchaMode | undefined
                  if (!next) return
                  set('captcha_after_failures', next === 'always' ? 0 : next === 'never' ? -1 : Math.max(1, form.captcha_after_failures || 3))
                }}
              >
                <ToggleGroupItem value="always">{s.captchaAlways}</ToggleGroupItem>
                <ToggleGroupItem value="after">{s.captchaAfter}</ToggleGroupItem>
                <ToggleGroupItem value="never">{s.captchaNever}</ToggleGroupItem>
              </ToggleGroup>
              {mode === 'after' && (
                <NumberField id="cfg-captcha" label={s.captchaAfterCount} value={form.captcha_after_failures} onChange={(n) => set('captcha_after_failures', n)} min={1} max={20} unit={s.times} />
              )}
            </div>
            <div className="grid gap-4 sm:grid-cols-2">
              <NumberField id="cfg-max" label={s.maxFailures} hint={s.maxFailuresHint} value={form.max_login_failures} onChange={(n) => set('max_login_failures', n)} min={0} max={100} unit={s.times} />
              <NumberField id="cfg-lock" label={s.lockout} value={form.lockout_minutes} onChange={(n) => set('lockout_minutes', n)} min={1} max={1440} unit={s.minutes} disabled={form.max_login_failures === 0} />
            </div>
            <Label className="items-start gap-3 rounded-md border p-3 font-normal">
              <Switch checked={form.single_login} onCheckedChange={(on) => set('single_login', on)} />
              <span className="grid gap-0.5">
                <span className="font-medium">{s.singleLogin}</span>
                <span className="text-xs text-muted-foreground">{s.singleLoginHint}</span>
              </span>
            </Label>
          </CardContent>
        </Card>
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2"><Clock className="size-4 text-muted-foreground" /> {s.session}</CardTitle>
            <CardDescription>{s.sessionHint}</CardDescription>
          </CardHeader>
          <CardContent>
            <NumberField id="cfg-session" label={s.sessionHours} value={form.session_hours} onChange={(n) => set('session_hours', n)} min={1} max={720} unit={s.hours} />
          </CardContent>
        </Card>
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2"><HardDriveUpload className="size-4 text-muted-foreground" /> {s.upload}</CardTitle>
            <CardDescription>{s.uploadHint}</CardDescription>
          </CardHeader>
          <CardContent>
            <NumberField id="cfg-upload" label={s.uploadMax} value={form.upload_max_mb} onChange={(n) => set('upload_max_mb', n)} min={1} max={4096} unit="MB" />
          </CardContent>
        </Card>
      </fieldset>
      <div className="reveal mt-4 grid gap-4 lg:grid-cols-2">
        <MailCard />
        <BundleCard />
      </div>
    </form>
  )
}
