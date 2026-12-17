import { useQuery } from '@tanstack/react-query'
import { ArrowRight, ListTree, ScrollText, ShieldCheck, Users, Webhook } from 'lucide-react'
import { useState } from 'react'
import { Link } from 'react-router'
import { Bar, BarChart, CartesianGrid, XAxis, YAxis } from 'recharts'
import { MethodBadge } from '@/components/common'
import { Button } from '@/components/ui/button'
import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { type ChartConfig, ChartContainer, ChartLegend, ChartLegendContent, ChartTooltip, ChartTooltipContent } from '@/components/ui/chart'
import { Skeleton } from '@/components/ui/skeleton'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { fmt, menuTitle, useLocale, useT } from '@/i18n'
import { PluginSlot } from '@/lib/plugin-slots'
import { api } from '@/lib/api'
import { MenuIcon } from '@/lib/icons'
import { flattenMenus, useMe, useMyMenus, isPage } from '@/lib/queries'
import { cn } from '@/lib/utils'
import { StatusBadge } from '@/pages/system/logs'
import type { Activity, Stats } from '@/lib/types'

const STATS = [
  { key: 'users', icon: Users, path: '/system/users' },
  { key: 'roles', icon: ShieldCheck, path: '/system/roles' },
  { key: 'menus', icon: ListTree, path: '/system/menus' },
  { key: 'apis', icon: Webhook, path: '/system/apis' },
  { key: 'operation_logs', icon: ScrollText, path: '/system/logs' },
] as const

// Validated pair (dataviz palette check, light + dark): series blue, status red.
const CHART: ChartConfig = {
  success: { color: 'var(--chart-success)' },
  error: { color: 'var(--chart-error)' },
}

function useRelativeTime() {
  const locale = useLocale((s) => s.locale)
  const rtf = new Intl.RelativeTimeFormat(locale, { numeric: 'auto' })
  return (iso: string) => {
    const secs = Math.round((new Date(iso).getTime() - Date.now()) / 1000)
    const [value, unit]: [number, Intl.RelativeTimeFormatUnit] =
      Math.abs(secs) < 60 ? [secs, 'second'] : Math.abs(secs) < 3600 ? [Math.round(secs / 60), 'minute']
        : Math.abs(secs) < 86400 ? [Math.round(secs / 3600), 'hour'] : [Math.round(secs / 86400), 'day']
    return rtf.format(value, unit)
  }
}

function ActivityCard({ activity, days, setDays, loading }: { activity?: Activity; days: number; setDays: (d: number) => void; loading: boolean }) {
  const t = useT()
  const locale = useLocale((s) => s.locale)
  const config: ChartConfig = { success: { ...CHART.success, label: t.dashboard.success }, error: { ...CHART.error, label: t.dashboard.failed } }
  const dayLabel = new Intl.DateTimeFormat(locale, { month: 'numeric', day: 'numeric' })
  const data = (activity?.days ?? []).map((d) => ({ ...d, label: dayLabel.format(new Date(`${d.date}T00:00:00`)) }))
  const total = data.reduce((n, d) => n + d.success + d.error, 0)
  const errors = data.reduce((n, d) => n + d.error, 0)
  const rate = total ? `${((errors / total) * 100).toFixed(1)}%` : '0%'

  return (
    <Card className="lg:col-span-2">
      <CardHeader>
        <CardTitle>{t.dashboard.activity}</CardTitle>
        <CardDescription>{activity ? fmt(t.dashboard.totalOps, { total, rate }) : t.dashboard.activityHint}</CardDescription>
        <CardAction>
          <ToggleGroup variant="outline" size="sm" value={[String(days)]} onValueChange={(v) => v[0] && setDays(Number(v[0]))}>
            {[7, 14, 30].map((d) => <ToggleGroupItem key={d} value={String(d)}>{fmt(t.dashboard.lastDays, { days: d })}</ToggleGroupItem>)}
          </ToggleGroup>
        </CardAction>
      </CardHeader>
      <CardContent>
        {loading && !activity ? (
          <Skeleton className="h-64 w-full" />
        ) : (
          <ChartContainer config={config} className="reveal h-64 w-full">
            <BarChart data={data} margin={{ left: -16, right: 4 }} barCategoryGap="28%">
              <CartesianGrid vertical={false} strokeDasharray="0" className="stroke-border/60" />
              <XAxis dataKey="label" tickLine={false} axisLine={false} tickMargin={8} minTickGap={16} />
              <YAxis allowDecimals={false} tickLine={false} axisLine={false} width={40} />
              <ChartTooltip cursor={{ fill: 'var(--muted)', opacity: 0.6 }} content={<ChartTooltipContent />} />
              <ChartLegend content={<ChartLegendContent />} />
              {/* The card surface stroke draws the 2px gap between stacked segments. */}
              <Bar dataKey="success" stackId="a" fill="var(--color-success)" stroke="var(--card)" strokeWidth={2} radius={[0, 0, 4, 4]} />
              <Bar dataKey="error" stackId="a" fill="var(--color-error)" stroke="var(--card)" strokeWidth={2} radius={[4, 4, 0, 0]} />
            </BarChart>
          </ChartContainer>
        )}
        <table className="sr-only">
          <caption>{t.dashboard.activityHint}</caption>
          <thead><tr><th>{t.logs.time}</th><th>{t.dashboard.success}</th><th>{t.dashboard.failed}</th></tr></thead>
          <tbody>{data.map((d) => <tr key={d.date}><td>{d.date}</td><td>{d.success}</td><td>{d.error}</td></tr>)}</tbody>
        </table>
      </CardContent>
    </Card>
  )
}

function RecentCard({ activity, loading }: { activity?: Activity; loading: boolean }) {
  const t = useT()
  const ago = useRelativeTime()
  return (
    <Card>
      <CardHeader>
        <CardTitle>{t.dashboard.recent}</CardTitle>
        <CardDescription>{t.dashboard.recentHint}</CardDescription>
      </CardHeader>
      <CardContent className="grid gap-1">
        {loading && !activity && Array.from({ length: 5 }, (_, i) => <Skeleton key={i} className="h-9 w-full" />)}
        {activity?.recent.length === 0 && <p className="py-10 text-center text-sm text-muted-foreground">{t.dashboard.noRecent}</p>}
        {activity?.recent.map((l) => (
          <div key={l.id} className="reveal flex items-center gap-2 rounded-md px-2 py-1.5 text-sm hover:bg-muted/60">
            <MethodBadge method={l.method} />
            <code className="min-w-0 flex-1 truncate font-mono text-xs" title={l.path}>{l.path}</code>
            <StatusBadge status={l.status} />
            <span className="w-20 shrink-0 text-right text-xs text-muted-foreground" title={new Date(l.created_at).toLocaleString()}>{ago(l.created_at)}</span>
          </div>
        ))}
      </CardContent>
    </Card>
  )
}

export default function DashboardPage() {
  const t = useT()
  const { data: me } = useMe()
  const { data: menus = [] } = useMyMenus()
  const [days, setDays] = useState(14)
  const { data: stats } = useQuery({ queryKey: ['stats'], queryFn: () => api.get<Stats>('/dashboard/stats') })
  const activity = useQuery({
    queryKey: ['activity', days],
    queryFn: () => api.get<Activity>('/dashboard/activity', { days, tz_offset: -new Date().getTimezoneOffset() }),
  })
  const pages = flattenMenus(menus).filter((m) => isPage(m) && !m.hidden && m.path !== '/dashboard')
  const allowed = new Set(pages.map((m) => m.path))
  const hour = new Date().getHours()
  const greeting = hour < 12 ? t.dashboard.goodMorning : hour < 18 ? t.dashboard.goodAfternoon : t.dashboard.goodEvening
  const today = new Intl.DateTimeFormat(useLocale.getState().locale, { dateStyle: 'full' }).format(new Date())
  const labels = { users: t.dashboard.users, roles: t.dashboard.roles, menus: t.dashboard.menus, apis: t.dashboard.apis, operation_logs: t.dashboard.logs }

  return (
    <div className="grid gap-6">
      <PluginSlot name="dashboard.top" />
      <div>
        <h1 className="text-2xl font-semibold tracking-tight">{fmt(greeting, { name: me?.nickname || me?.username || '' })}</h1>
        <p className="text-sm text-muted-foreground">{today} · {t.dashboard.overview}</p>
      </div>

      <div className="grid grid-cols-[repeat(auto-fit,minmax(9.5rem,1fr))] gap-4">
        {STATS.map(({ key, icon: Icon, path }) => {
          const body = (
            <Card className={cn('h-full gap-2 transition', allowed.has(path) && 'hover:border-primary/40 hover:shadow-sm')}>
              <CardHeader className="flex flex-row items-center justify-between">
                <CardDescription>{labels[key]}</CardDescription>
                <span className="flex size-8 items-center justify-center rounded-md bg-primary/10 text-primary"><Icon className="size-4" /></span>
              </CardHeader>
              <CardContent>
                {stats ? <p className="reveal text-3xl font-semibold tabular-nums">{stats[key]}</p> : <Skeleton className="h-9 w-16" />}
              </CardContent>
            </Card>
          )
          return allowed.has(path) ? <Link key={key} to={path} className="rounded-xl focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none">{body}</Link> : <div key={key}>{body}</div>
        })}
      </div>

      <div className="grid gap-6 lg:grid-cols-3">
        <ActivityCard activity={activity.data} days={days} setDays={setDays} loading={activity.isLoading} />
        <RecentCard activity={activity.data} loading={activity.isLoading} />
      </div>

      <div className="grid gap-6 lg:grid-cols-3">
        <Card className="lg:col-span-2">
          <CardHeader>
            <CardTitle>{t.dashboard.quickLinks}</CardTitle>
            <CardDescription>{t.dashboard.quickLinksHint}</CardDescription>
          </CardHeader>
          <CardContent className="grid grid-cols-2 gap-3 sm:grid-cols-3 xl:grid-cols-4">
            {pages.map((m) => (
              <Link key={m.id} to={m.path} className="group flex items-center gap-3 rounded-lg border p-3 text-sm transition hover:border-primary/40 hover:bg-muted/40">
                <span className="flex size-9 shrink-0 items-center justify-center rounded-md bg-muted text-muted-foreground transition group-hover:bg-primary/10 group-hover:text-primary">
                  <MenuIcon name={m.icon} className="size-4" />
                </span>
                <span className="truncate font-medium">{menuTitle(t, m.title)}</span>
              </Link>
            ))}
          </CardContent>
        </Card>
        <Card>
          <CardHeader>
            <CardTitle>{t.dashboard.gettingStarted}</CardTitle>
            <CardDescription>{t.dashboard.howAccessWorks}</CardDescription>
            <CardAction>
              <Button variant="ghost" size="sm" nativeButton={false} render={<a href="/swagger-ui/" target="_blank" rel="noreferrer" />}>
                Swagger <ArrowRight />
              </Button>
            </CardAction>
          </CardHeader>
          <CardContent>
            <ol className="grid gap-3 text-sm text-muted-foreground">
              {[t.dashboard.step1, t.dashboard.step2, t.dashboard.step3].map((s, i) => (
                <li key={i} className="flex gap-3">
                  <span className="flex size-5 shrink-0 items-center justify-center rounded-full bg-primary/10 text-xs font-medium text-primary">{i + 1}</span>
                  <span>{s}</span>
                </li>
              ))}
            </ol>
          </CardContent>
        </Card>
      </div>
    </div>
  )
}
