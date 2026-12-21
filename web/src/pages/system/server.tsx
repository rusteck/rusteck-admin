import { useQuery } from '@tanstack/react-query'
import { Cpu, HardDrive, MemoryStick, RotateCw, Server, TriangleAlert } from 'lucide-react'
import { useState } from 'react'
import { PageHeader } from '@/components/common'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Label } from '@/components/ui/label'
import { Progress } from '@/components/ui/progress'
import { ServerSkeleton, TextSkeleton } from '@/components/page-skeleton'
import { SAMPLE_TIME } from '@/lib/format'
import { Switch } from '@/components/ui/switch'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { cn } from '@/lib/utils'
import type { ServerInfo } from '@/lib/types'

function bytes(n: number) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let i = 0
  while (n >= 1024 && i < units.length - 1) {
    n /= 1024
    i++
  }
  return `${n.toFixed(i >= 3 ? 1 : 0)} ${units[i]}`
}

const pct = (used: number, total: number) => (total ? (used / total) * 100 : 0)

function useDuration() {
  const t = useT()
  return (secs: number) => {
    const d = Math.floor(secs / 86400)
    const h = Math.floor((secs % 86400) / 3600)
    const m = Math.floor((secs % 3600) / 60)
    const s = secs % 60
    return d ? fmt(t.server.days, { d, h, m }) : h ? fmt(t.server.hours, { h, m }) : fmt(t.server.minutes, { m, s })
  }
}

/** A usage bar that turns amber above 70% and red above 90% (the number is always shown too). */
function Meter({ value, className }: { value: number; className?: string }) {
  return (
    <Progress
      value={Math.min(100, value)}
      className={cn(
        'h-2',
        value >= 90 ? '[&_[data-slot=progress-indicator]]:bg-destructive' : value >= 70 && '[&_[data-slot=progress-indicator]]:bg-amber-500',
        className,
      )}
    />
  )
}

function Kpi({ icon: Icon, title, value, hint, usage }: { icon: typeof Cpu; title: string; value: string; hint: string; usage?: number }) {
  return (
    <Card className="gap-3">
      <CardHeader className="flex flex-row items-center justify-between">
        <CardDescription>{title}</CardDescription>
        <span className="flex size-8 items-center justify-center rounded-md bg-primary/10 text-primary"><Icon className="size-4" /></span>
      </CardHeader>
      <CardContent className="grid gap-2">
        <p className="text-2xl font-semibold tabular-nums">{value}</p>
        {usage !== undefined && <Meter value={usage} />}
        <p className="truncate text-xs text-muted-foreground" title={hint}>{hint}</p>
      </CardContent>
    </Card>
  )
}

function Facts({ rows }: { rows: [string, React.ReactNode][] }) {
  return (
    <dl className="grid grid-cols-[8rem_1fr] gap-x-4 gap-y-2.5 text-sm">
      {rows.map(([k, v]) => (
        <div key={k} className="contents">
          <dt className="text-muted-foreground">{k}</dt>
          <dd className="min-w-0 truncate tabular-nums">{v ?? '–'}</dd>
        </div>
      ))}
    </dl>
  )
}

export default function ServerPage() {
  const t = useT()
  const duration = useDuration()
  const [auto, setAuto] = useState(true)
  const query = useQuery({
    queryKey: ['server-info'],
    queryFn: () => api.get<ServerInfo>('/system/server'),
    refetchInterval: auto ? 5000 : false,
  })
  const s = query.data

  return (
    <>
      <PageHeader title={t.server.title} description={t.server.description}>
        <div className="flex items-center gap-3">
          <span className="hidden text-xs text-muted-foreground sm:inline">
            {query.dataUpdatedAt
              ? <span className="reveal">{fmt(t.server.updatedAt, { time: new Date(query.dataUpdatedAt).toLocaleTimeString() })}</span>
              : <TextSkeleton>{fmt(t.server.updatedAt, { time: SAMPLE_TIME })}</TextSkeleton>}
          </span>
          <Label className="font-normal">
            <Switch checked={auto} onCheckedChange={setAuto} />
            {t.server.autoRefresh}
          </Label>
          <Button variant="outline" size="icon-sm" onClick={() => query.refetch()} aria-label={t.common.refresh} title={t.common.refresh}>
            <RotateCw className={cn(query.isFetching && 'animate-spin')} />
          </Button>
        </div>
      </PageHeader>

      {!s ? (
        <ServerSkeleton />
      ) : (
        <div className="reveal grid gap-6">
          {!!s.warnings?.length && (
            <div role="alert" className="flex gap-3 rounded-lg border border-amber-500/50 bg-amber-500/10 p-4 text-sm">
              <TriangleAlert className="mt-0.5 size-4 shrink-0 text-amber-600" />
              <div className="grid gap-1">
                <p className="font-medium">{t.server.warnings}</p>
                {s.warnings.map((w) => <p key={w} className="text-muted-foreground">{w}</p>)}
              </div>
            </div>
          )}
          <div className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
            <Kpi icon={Cpu} title={t.server.cpu} value={`${s.cpu.usage.toFixed(1)}%`} usage={s.cpu.usage} hint={`${s.cpu.brand} · ${fmt(t.server.cores, { count: s.cpu.cores })}`} />
            <Kpi icon={MemoryStick} title={t.server.memory} value={`${pct(s.memory.used, s.memory.total).toFixed(1)}%`} usage={pct(s.memory.used, s.memory.total)} hint={fmt(t.server.usedOf, { used: bytes(s.memory.used), total: bytes(s.memory.total) })} />
            <Kpi icon={HardDrive} title={t.server.swap} value={`${pct(s.memory.swap_used, s.memory.swap_total).toFixed(1)}%`} usage={pct(s.memory.swap_used, s.memory.swap_total)} hint={fmt(t.server.usedOf, { used: bytes(s.memory.swap_used), total: bytes(s.memory.swap_total) })} />
            <Kpi icon={Server} title={t.server.process} value={bytes(s.process.memory)} hint={fmt(t.server.processHint, { cpu: `${s.process.cpu_usage.toFixed(1)}%` })} />
          </div>

          <div className="grid gap-6 lg:grid-cols-3">
            <Card>
              <CardHeader><CardTitle>{t.server.host}</CardTitle></CardHeader>
              <CardContent>
                <Facts rows={[
                  [t.server.hostname, s.host.hostname],
                  [t.server.os, [s.host.os, s.host.os_version].filter(Boolean).join(' ')],
                  [t.server.kernel, s.host.kernel],
                  [t.server.arch, s.host.arch],
                  [t.server.uptime, duration(s.host.uptime_secs)],
                  [t.server.load, s.host.load_average.map((l) => l.toFixed(2)).join(' / ')],
                ]} />
              </CardContent>
            </Card>
            <Card>
              <CardHeader><CardTitle>{t.server.runtime}</CardTitle></CardHeader>
              <CardContent>
                <Facts rows={[
                  [t.server.version, `rusteck v${s.process.version}`],
                  [t.server.pid, s.process.pid],
                  [t.server.database, s.process.database],
                  [t.server.serverUptime, duration(s.process.uptime_secs)],
                ]} />
              </CardContent>
            </Card>
            <Card>
              <CardHeader>
                <CardTitle>{t.server.perCore}</CardTitle>
                <CardDescription>{s.cpu.brand}</CardDescription>
              </CardHeader>
              <CardContent className="grid grid-cols-2 gap-x-4 gap-y-2">
                {s.cpu.per_core.map((u, i) => (
                  <div key={i} className="grid grid-cols-[2rem_1fr_3rem] items-center gap-2 text-xs">
                    <span className="text-muted-foreground tabular-nums">#{i}</span>
                    <Meter value={u} className="h-1.5" />
                    <span className="text-right tabular-nums">{u.toFixed(0)}%</span>
                  </div>
                ))}
              </CardContent>
            </Card>
          </div>

          <Card>
            <CardHeader><CardTitle>{t.server.disks}</CardTitle></CardHeader>
            <CardContent>
              <div className="overflow-hidden rounded-lg border">
                <Table>
                  <TableHeader className="bg-muted/50">
                    <TableRow>
                      <TableHead>{t.server.mount}</TableHead>
                      <TableHead>{t.server.fs}</TableHead>
                      <TableHead>{t.server.size}</TableHead>
                      <TableHead>{t.server.free}</TableHead>
                      <TableHead className="w-64">{t.server.used}</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {s.disks.map((d) => {
                      const used = pct(d.total - d.available, d.total)
                      return (
                        <TableRow key={`${d.name}${d.mount_point}`}>
                          <TableCell><code className="font-mono text-xs">{d.mount_point}</code></TableCell>
                          <TableCell className="text-muted-foreground">{d.file_system}</TableCell>
                          <TableCell className="tabular-nums">{bytes(d.total)}</TableCell>
                          <TableCell className="tabular-nums">{bytes(d.available)}</TableCell>
                          <TableCell>
                            <div className="flex items-center gap-2">
                              <Meter value={used} className="flex-1" />
                              <span className="w-12 text-right text-xs tabular-nums">{used.toFixed(1)}%</span>
                            </div>
                          </TableCell>
                        </TableRow>
                      )
                    })}
                  </TableBody>
                </Table>
              </div>
            </CardContent>
          </Card>
        </div>
      )}
    </>
  )
}
