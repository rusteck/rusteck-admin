import { Card, CardContent, CardHeader } from '@/components/ui/card'
import { Skeleton } from '@/components/ui/skeleton'
import { fmt, useT } from '@/i18n'
import type { Messages } from '@/i18n/en'
import { PAGE_TABLES, tableShape } from '@/lib/table-shape'
import { SAMPLE_TIME } from '@/lib/format'
import { cn } from '@/lib/utils'

/*
 * Placeholders shaped like the page being loaded, so nothing moves when it arrives: every text
 * line, card, toolbar and table row is a gray block of the real one's size. Card heights were
 * measured on the seeded pages at 1440 px; tables reuse what the table measured last time
 * (lib/table-shape). Keep a shape in step with its page when the page's layout changes.
 */

type Shape = 'table' | 'files' | 'dicts' | 'dashboard' | 'server' | 'settings' | 'profile' | 'plugins' | 'codegen'

const SHAPES: Record<string, Shape> = {
  dashboard: 'dashboard',
  profile: 'profile',
  'system/files': 'files',
  'system/dicts': 'dicts',
  'system/server': 'server',
  'system/settings': 'settings',
  'system/plugins': 'plugins',
  'system/codegen': 'codegen',
}

/**
 * Text not shown yet, as a gray block of exactly its size: same font, same line, invisible ink.
 * Pass a sample of the same length when the real text is unknown.
 */
export function TextSkeleton({ children }: { children: string }) {
  return <span className="animate-pulse rounded-md bg-muted-foreground/15 box-decoration-clone text-transparent select-none">{children}</span>
}

/** One line of unknown text: a bar as tall as the font inside a box as tall as the line. */
function Line({ line, font, width, className }: { line: number; font: number; width: number | string; className?: string }) {
  return (
    <div className={cn('flex items-center', className)} style={{ height: line }}>
      <Skeleton style={{ height: font, width }} />
    </div>
  )
}

function headerOf(t: Messages, component: string): { title: string; description?: string } | null {
  const pages: Record<string, { title: string; description?: string }> = {
    'system/users': t.users,
    'system/departments': t.departments,
    'system/positions': t.positions,
    'system/roles': t.roles,
    'system/menus': t.menuAdmin,
    'system/apis': t.apiAdmin,
    'system/logs': t.logs,
    'system/login-logs': t.loginLogs,
    'system/dicts': t.dicts,
    'system/server': t.server,
    'system/params': t.params,
    'system/files': t.files,
    'system/settings': t.sysConfig,
    'system/api-tokens': t.apiTokens,
    'system/error-logs': t.errorLogs,
    'system/export-templates': t.exportTemplates,
    'system/jobs': t.jobs,
    'system/plugins': t.plugins,
    'system/codegen': t.codegen,
    profile: { title: t.profile.title, description: fmt(t.profile.signedInAs, { name: 'admin' }) },
  }
  return pages[component] ?? null
}

/** A default-size button with its real label, so it is exactly as wide. */
function ButtonSkeleton({ label, icon }: { label: string; icon?: boolean }) {
  return (
    <span className="inline-flex h-8 shrink-0 animate-pulse items-center gap-1.5 rounded-lg border border-transparent bg-muted-foreground/15 px-2.5 text-sm font-medium text-transparent select-none">
      {icon && <span className="size-4" />}
      {label}
    </span>
  )
}

/** A role badge (the seeded admin's) before the user is known. */
export function RoleBadgeSkeleton() {
  return (
    <span className="inline-flex h-5 animate-pulse items-center rounded-4xl border border-transparent bg-muted-foreground/15 px-2 py-0.5 text-xs font-medium text-transparent select-none">
      Super Admin
    </span>
  )
}

/** Controls some pages keep beside their title, drawn at their real size so they wrap the same way. */
function HeaderActions({ component }: { component: string }) {
  const t = useT()
  switch (component) {
    case 'system/server':
      return (
        <div className="flex items-center gap-3">
          <span className="hidden text-xs sm:inline"><TextSkeleton>{fmt(t.server.updatedAt, { time: SAMPLE_TIME })}</TextSkeleton></span>
          <span className="flex items-center gap-2 text-sm">
            <Skeleton className="h-[18.4px] w-8 rounded-full" />
            <TextSkeleton>{t.server.autoRefresh}</TextSkeleton>
          </span>
          <Skeleton className="size-7" />
        </div>
      )
    case 'system/settings':
      return (
        <div className="flex gap-2">
          <ButtonSkeleton label={t.common.reset} />
          <ButtonSkeleton label={t.common.save} icon />
        </div>
      )
    case 'profile':
      return <RoleBadgeSkeleton />
    case 'system/codegen':
      return <ButtonSkeleton label={t.codegenTemplates.open} icon />
    default:
      return null
  }
}

/** The PageHeader (title 28 px + description 20 px, actions on the right) as skeleton text. */
function Header({ component, title }: { component: string; title?: string }) {
  const t = useT()
  const known = headerOf(t, component)
  const name = known?.title ?? title
  return (
    <div className="mb-4 flex flex-wrap items-end justify-between gap-3">
      <div>
        <h1 className="text-xl font-semibold tracking-tight">{name ? <TextSkeleton>{name}</TextSkeleton> : <Line line={28} font={20} width={160} />}</h1>
        {known?.description ? <p className="text-sm"><TextSkeleton>{known.description}</TextSkeleton></p> : <Line line={20} font={14} width={288} />}
      </div>
      <div className="flex flex-wrap items-center gap-2"><HeaderActions component={component} /></div>
    </div>
  )
}

/** Card title and description lines, as CardHeader lays them out. */
function CardHead({ wide = 224 }: { wide?: number }) {
  return (
    <CardHeader className="gap-2">
      <Line line={16} font={16} width={112} />
      <Line line={20} font={14} width={wide} />
    </CardHeader>
  )
}

/** A card of a fixed height with label + input rows, clipped to that height. */
function FormCard({ height, fields, className }: { height: number; fields: number; className?: string }) {
  return (
    <Card className={cn('overflow-hidden', className)} style={{ height }}>
      <CardHead />
      <CardContent className="grid gap-4">
        {Array.from({ length: fields }, (_, i) => (
          <div key={i} className="grid gap-2">
            <Line line={14} font={14} width={80} />
            <Skeleton className="h-8 w-full" />
          </div>
        ))}
      </CardContent>
    </Card>
  )
}

/** One toolbar item: a gray block, or an invisible 1-px spacer for a hidden form input. */
function Block({ w, h }: { w: number; h: number }) {
  return w < 4 || h < 4 ? <span style={{ width: w, height: h }} /> : <Skeleton className="max-w-full shrink-0" style={{ width: w, height: h }} />
}

/** A DataTable while it loads, from the last measured shape of table `id`. */
export function TableSkeleton({ id, tiles }: { id?: string; tiles?: React.ReactNode }) {
  const shape = tableShape(id)
  const widths = [70, 55, 80, 45, 60]
  return (
    <div className="grid gap-3">
      {/* The toolbar's items at their real sizes, laid out like DataTable's, so it wraps alike. */}
      <div className="flex flex-wrap items-center gap-2">
        {shape.bar.left.map(([w, h], i) => <Block key={i} w={w} h={h} />)}
        <div className="ml-auto flex items-center gap-1">
          {shape.bar.right.map(([w, h], i) => <Block key={i} w={w} h={h} />)}
        </div>
      </div>
      {shape.rows > 0 && <div className="overflow-hidden rounded-lg border">
        <div className="flex h-10 items-center gap-6 border-b bg-muted/50 px-2">
          {widths.map((w, i) => <Skeleton key={i} className="h-3.5 flex-1" style={{ maxWidth: w }} />)}
        </div>
        {Array.from({ length: shape.rows }, (_, i) => (
          <div key={i} className="flex items-center gap-6 border-b px-2 last:border-0" style={{ height: shape.rowHeight }}>
            {widths.map((w, j) => <Skeleton key={j} className="h-4 flex-1" style={{ maxWidth: `${widths[(i + j) % 5] + w / 4}%` }} />)}
          </div>
        ))}
      </div>}
      {shape.rows === 0 && tiles}
      {shape.pagination && (
        <div className="flex h-7 items-center justify-end gap-2">
          <Skeleton className="mr-auto h-3.5 w-32" />
          <Skeleton className="h-7 w-28" />
          <Skeleton className="h-7 w-40" />
        </div>
      )}
    </div>
  )
}

function StatTiles({ count, height, className }: { count: number; height: number; className: string }) {
  return (
    <div className={className}>
      {Array.from({ length: count }, (_, i) => (
        <Card key={i} className="gap-2 overflow-hidden" style={{ height }}>
          <CardHeader className="flex flex-row items-center justify-between">
            <Line line={20} font={14} width={56} />
            <Skeleton className="size-8" />
          </CardHeader>
          <CardContent><Line line={36} font={28} width={72} /></CardContent>
        </Card>
      ))}
    </div>
  )
}

/** Server monitor: four gauges, host / runtime / cores, then disks. */
export function ServerSkeleton() {
  return (
    <div className="grid gap-6">
      <StatTiles count={4} height={148} className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4" />
      <div className="grid gap-6 lg:grid-cols-3">
        {Array.from({ length: 3 }, (_, i) => <FormCard key={i} height={302} fields={4} />)}
      </div>
      <FormCard height={185.5} fields={2} />
    </div>
  )
}

/** Plugin cards (inside the page's two-column grid). */
export function PluginsSkeleton() {
  return (
    <>
      <FormCard height={318} fields={3} />
      <FormCard height={318} fields={3} />
    </>
  )
}

/** System settings: login security on the left, session and upload on the right, then mail and transfer. */
export function SettingsSkeleton() {
  return (
    <>
      <div className="grid gap-4 lg:grid-cols-2">
        <FormCard className="lg:row-span-2" height={386} fields={4} />
        <FormCard height={185} fields={1} />
        <FormCard height={185} fields={1} />
      </div>
      <div className="mt-4 grid gap-4 lg:grid-cols-2">
        <FormCard height={180} fields={1} />
        <FormCard height={180} fields={1} />
      </div>
    </>
  )
}

function Body({ shape, component }: { shape: Shape; component: string }) {
  switch (shape) {
    case 'files':
      return (
        <div className="grid items-start gap-6 lg:grid-cols-[15rem_minmax(0,1fr)]">
        <Card className="gap-3">
          <CardHeader className="flex h-6 items-center justify-between">
            <Line line={20} font={14} width={32} />
          </CardHeader>
          <CardContent className="grid gap-0.5">
            {Array.from({ length: 4 }, (_, i) => <Skeleton key={i} className="h-8 w-full" />)}
          </CardContent>
        </Card>
        <Card className="overflow-hidden" style={{ height: 608 }}>
          <CardContent className="grid gap-3">
            <TableSkeleton
              id="files"
              tiles={
                <div className="grid grid-cols-[repeat(auto-fill,minmax(10rem,1fr))] gap-3">
                  {Array.from({ length: 12 }, (_, i) => <Skeleton key={i} className="aspect-[4/5] rounded-lg" />)}
                </div>
              }
            />
          </CardContent>
        </Card>
        </div>
      )
    case 'dicts':
      return (
        <div className="grid items-start gap-6 lg:grid-cols-[20rem_1fr]">
          <Card className="gap-3 overflow-hidden" style={{ height: 219 }}>
            <CardHead wide={0} />
            <CardContent className="grid gap-2">
              <Skeleton className="h-8 w-full" />
              {Array.from({ length: 2 }, (_, i) => <Skeleton key={i} className="h-11 w-full" />)}
            </CardContent>
          </Card>
          <Card className="overflow-hidden" style={{ height: 334.5 }}>
            <CardHead wide={320} />
            <CardContent><TableSkeleton id="dict-items" /></CardContent>
          </Card>
        </div>
      )
    case 'server':
      return <ServerSkeleton />
    case 'settings':
      return <SettingsSkeleton />
    case 'profile':
      return (
        <div className="grid gap-6 lg:grid-cols-2">
          <FormCard height={430} fields={4} />
          <FormCard height={430} fields={3} />
        </div>
      )
    case 'plugins':
      return <div className="grid grid-cols-1 gap-4 xl:grid-cols-2"><PluginsSkeleton /></div>
    case 'codegen':
      return (
        <div className="grid gap-4">
          <Card className="overflow-hidden" style={{ height: 52 }}><CardContent><Line line={20} font={14} width={320} /></CardContent></Card>
          <FormCard height={276} fields={3} />
          <FormCard height={179} fields={1} />
          <div className="flex justify-end gap-2">
            <Skeleton className="h-8 w-24" />
            <Skeleton className="h-8 w-24" />
          </div>
        </div>
      )
    default:
      return (
        <Card>
          <CardContent><TableSkeleton id={PAGE_TABLES[component]} /></CardContent>
        </Card>
      )
  }
}

function DashboardSkeleton() {
  return (
    <div className="grid gap-6">
      <div>
        <Line line={32} font={24} width={240} />
        <Line line={20} font={14} width={200} />
      </div>
      <StatTiles count={5} height={108} className="grid grid-cols-[repeat(auto-fit,minmax(9.5rem,1fr))] gap-4" />
      <div className="grid gap-6 lg:grid-cols-3">
        <FormCard className="lg:col-span-2" height={378} fields={0} />
        <FormCard height={378} fields={5} />
      </div>
      <div className="grid gap-6 lg:grid-cols-3">
        <FormCard className="lg:col-span-2" height={378} fields={0} />
        <FormCard height={378} fields={4} />
      </div>
    </div>
  )
}

/** The placeholder for a page `component` (e.g. `system/users`) whose code or data is loading. */
export function PageSkeleton({ component, title }: { component: string; title?: string }) {
  const shape = SHAPES[component] ?? 'table'
  if (shape === 'dashboard') return <div className="skeleton-in" aria-busy="true"><DashboardSkeleton /></div>
  return (
    <div className="skeleton-in" aria-busy="true">
      <Header component={component} title={title} />
      <Body shape={shape} component={component} />
    </div>
  )
}
