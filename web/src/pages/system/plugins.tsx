import { useMutation, useQuery } from '@tanstack/react-query'
import { PackageOpen, Puzzle, Timer, Upload } from 'lucide-react'
import { useRef } from 'react'
import { Link } from 'react-router'
import { toast } from 'sonner'
import { MethodBadge, PageHeader } from '@/components/common'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { PluginsSkeleton } from '@/components/page-skeleton'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { usePermission } from '@/lib/permission'
import { errorMessage } from '@/lib/queries'

interface PluginInfo {
  name: string
  version: string
  description: string
  routes: { method: string; path: string; description: string; tier: 'protected' | 'session' }[]
  pages: string[]
  jobs: string[]
}

export default function PluginsPage() {
  const t = useT()
  const can = usePermission()
  const { data, isLoading } = useQuery({ queryKey: ['plugins'], queryFn: () => api.get<PluginInfo[]>('/plugins') })
  // Packaging and importing write to the source tree: only with CODEGEN_ROOT.
  const codegen = useQuery({ queryKey: ['codegen-info'], queryFn: () => api.get<{ writable: boolean; generated: string[] }>('/codegen'), retry: false })
  const writable = codegen.data?.writable ?? false
  const file = useRef<HTMLInputElement>(null)
  const install = useMutation({
    mutationFn: (f: File) => api.upload<{ name: string; version: string }>('/plugins/import', [f]),
    onSuccess: (m) => toast.success(fmt(t.plugins.imported, { name: m.name })),
    onError: (e) => toast.error(errorMessage(e)),
  })
  const pack = (name: string) => api.download(`/plugins/${name}/package`).catch((e) => toast.error(errorMessage(e)))
  return (
    <>
      <PageHeader title={t.plugins.title} description={t.plugins.description}>
        {writable && can('system:plugin:import') && (
          <>
            <input ref={file} type="file" accept=".zip" hidden onChange={(e) => { const f = e.target.files?.[0]; if (f) install.mutate(f); e.target.value = '' }} />
            <Button size="sm" variant="outline" disabled={install.isPending} onClick={() => file.current?.click()} title={t.plugins.importHint}>
              <Upload /> {t.plugins.import}
            </Button>
          </>
        )}
      </PageHeader>
      <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
        {isLoading && <PluginsSkeleton />}
        {data?.map((p) => (
          <Card key={p.name} className="reveal min-w-0">
            <CardHeader>
              <CardTitle className="flex items-center gap-2">
                <span className="grid size-8 place-items-center rounded-md bg-primary/10 text-primary"><Puzzle className="size-4" /></span>
                <code className="font-mono">{p.name}</code>
                <Badge variant="outline" className="font-mono">v{p.version}</Badge>
                {writable && can('system:plugin:package') && (
                  <Button variant="ghost" size="icon-sm" className="ml-auto" title={t.plugins.package} aria-label={t.plugins.package} onClick={() => pack(p.name)}>
                    <PackageOpen />
                  </Button>
                )}
              </CardTitle>
              <CardDescription>{p.description}</CardDescription>
            </CardHeader>
            <CardContent className="grid gap-4 text-sm">
              <section className="grid gap-1.5">
                <h3 className="text-xs font-medium text-muted-foreground">{t.plugins.routes} · {p.routes.length}</h3>
                <ul className="grid gap-1">
                  {p.routes.map((r) => (
                    <li key={`${r.method} ${r.path}`} className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5">
                      <MethodBadge method={r.method} />
                      <code className="min-w-0 font-mono text-xs break-words">{r.path}</code>
                      <span className="hidden truncate text-xs text-muted-foreground sm:inline">{r.description}</span>
                      {r.tier === 'session' && <Badge variant="secondary" className="ml-auto shrink-0">{t.plugins.anyUser}</Badge>}
                    </li>
                  ))}
                </ul>
              </section>
              <div className="grid gap-4 sm:grid-cols-2">
                <section className="grid gap-1.5">
                  <h3 className="text-xs font-medium text-muted-foreground">{t.plugins.pages}</h3>
                  {p.pages.length === 0 ? <span className="text-muted-foreground">–</span> : p.pages.map((path) => (
                    <Link key={path} to={path} className="font-mono text-xs text-primary underline-offset-4 hover:underline">{path}</Link>
                  ))}
                </section>
                <section className="grid gap-1.5">
                  <h3 className="text-xs font-medium text-muted-foreground">{t.plugins.jobs}</h3>
                  {p.jobs.length === 0 ? <span className="text-muted-foreground">–</span> : p.jobs.map((key) => (
                    <span key={key} className="flex items-center gap-1.5 font-mono text-xs"><Timer className="size-3.5 text-muted-foreground" /> {key}</span>
                  ))}
                </section>
              </div>
            </CardContent>
          </Card>
        ))}
        <Card className="border-dashed bg-transparent shadow-none">
          <CardHeader>
            <CardTitle>{t.plugins.writeYourOwn}</CardTitle>
            <CardDescription>{t.plugins.howTo}</CardDescription>
          </CardHeader>
          <CardContent>
            <ol className="grid list-decimal gap-1.5 pl-5 text-sm text-muted-foreground">
              <li>{t.plugins.step1} <code className="font-mono text-xs text-foreground">server/src/plugins/&lt;name&gt;/</code></li>
              <li>{t.plugins.step2} <code className="font-mono text-xs text-foreground">plugins::installed()</code></li>
              <li>{t.plugins.step3} <code className="font-mono text-xs text-foreground">web/src/pages/plugins/&lt;name&gt;/</code></li>
              <li>{t.plugins.step4} <code className="font-mono text-xs text-foreground">web/src/plugins/&lt;name&gt;/index.tsx</code></li>
            </ol>
          </CardContent>
        </Card>
      </div>
    </>
  )
}
