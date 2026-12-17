import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Check, Copy, Plus, TriangleAlert } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { ConfirmButton, Field, PageHeader, useForm } from '@/components/common'
import { type Column, DataTable, usePaging } from '@/components/data-table'
import { SearchInput } from '@/components/search-input'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Checkbox } from '@/components/ui/checkbox'
import { Label } from '@/components/ui/label'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { usePermission } from '@/lib/permission'
import { errorMessage, formatTime } from '@/lib/queries'
import type { Page } from '@/lib/types'

interface Token {
  id: number
  name: string
  user_id: number
  username: string
  prefix: string
  expires_at: string | null
  last_used_at: string | null
  scopes: number[] | null
  rate_limit: number | null
  created_at: string
}

interface ApiItem { id: number; path: string; method: string; api_group: string; description: string }

interface UserOption {
  id: number
  username: string
  nickname: string
}

const EXPIRY_DAYS = [7, 30, 90, 365, 0] as const

function CreateDialog({ onClose }: { onClose: () => void }) {
  const t = useT()
  const s = t.apiTokens
  const queryClient = useQueryClient()
  const form = useForm({ name: '', user_id: '', expires_days: '90', rate_limit: '' })
  const [scoped, setScoped] = useState(false)
  const [scopes, setScopes] = useState<Set<number>>(new Set())
  const [apiFilter, setApiFilter] = useState('')
  const apis = useQuery({
    queryKey: ['apis', 'all'],
    queryFn: () => api.get<Page<ApiItem>>('/apis', { page: 1, page_size: 500 }),
    enabled: scoped,
  })
  const shown = (apis.data?.list ?? []).filter((a) => `${a.method} ${a.path} ${a.description} ${a.api_group}`.toLowerCase().includes(apiFilter.toLowerCase()))
  const toggle = (id: number, on: boolean) => {
    const next = new Set(scopes)
    if (on) next.add(id)
    else next.delete(id)
    setScopes(next)
  }
  const [created, setCreated] = useState<string | null>(null)
  const [copied, setCopied] = useState(false)
  const users = useQuery({
    queryKey: ['users', 'options'],
    queryFn: () => api.get<Page<UserOption>>('/users', { page: 1, page_size: 200 }),
  })
  const items = (users.data?.list ?? []).map((u) => ({ value: String(u.id), label: `${u.username} · ${u.nickname}` }))
  const save = useMutation({
    mutationFn: () =>
      api.post<{ token: string }>('/api-tokens', {
        name: form.value.name,
        user_id: Number(form.value.user_id),
        expires_days: Number(form.value.expires_days),
        scopes: scoped ? [...scopes] : null,
        rate_limit: form.value.rate_limit ? Number(form.value.rate_limit) : null,
      }),
    onSuccess: (r) => {
      setCreated(r.token)
      queryClient.invalidateQueries({ queryKey: ['api-tokens'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const copy = async () => {
    if (!created) return
    await navigator.clipboard.writeText(created)
    setCopied(true)
    toast.success(s.copied)
  }
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>{created ? s.createdTitle : s.new}</DialogTitle>
          <DialogDescription>{created ? s.createdHint : s.newHint}</DialogDescription>
        </DialogHeader>
        {created ? (
          <div className="grid gap-3">
            <div className="flex items-center gap-2 rounded-md border bg-muted/50 p-2">
              <code className="min-w-0 flex-1 font-mono text-sm break-all select-all">{created}</code>
              <Button variant="outline" size="icon-sm" onClick={copy} aria-label={s.copy} title={s.copy}>{copied ? <Check /> : <Copy />}</Button>
            </div>
            <p className="flex items-start gap-2 text-xs text-muted-foreground">
              <TriangleAlert className="mt-0.5 size-3.5 shrink-0 text-amber-500" /> {s.once}
            </p>
            <pre className="overflow-x-auto rounded-md bg-muted p-2 font-mono text-xs">{`curl -H "Authorization: Bearer ${created.slice(0, 10)}…" ${location.origin}/api/auth/me`}</pre>
            <p className="text-xs text-muted-foreground">{s.mcpHint}</p>
            <pre className="overflow-x-auto rounded-md bg-muted p-2 font-mono text-xs">{`claude mcp add --transport http rusteck ${location.origin}/api/mcp \\\n  --header "Authorization: Bearer ${created}"`}</pre>
          </div>
        ) : (
          <form id="token-form" className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
            <Field label={s.name} htmlFor="tk-name">
              <Input id="tk-name" placeholder={s.namePlaceholder} value={form.value.name} onChange={(e) => form.set('name', e.target.value)} maxLength={64} required />
            </Field>
            <Field label={s.user} htmlFor="tk-user">
              <Select items={items} value={form.value.user_id || null} onValueChange={(v) => form.set('user_id', String(v ?? ''))}>
                <SelectTrigger id="tk-user" className="w-full"><SelectValue placeholder={t.common.select} /></SelectTrigger>
                <SelectContent>{items.map((o) => <SelectItem key={o.value} value={o.value}>{o.label}</SelectItem>)}</SelectContent>
              </Select>
              <p className="text-xs text-muted-foreground">{s.userHint}</p>
            </Field>
            <Field label={s.expires} htmlFor="tk-exp">
              <Select
                items={EXPIRY_DAYS.map((d) => ({ value: String(d), label: d ? fmt(s.days, { days: d }) : s.never }))}
                value={form.value.expires_days}
                onValueChange={(v) => form.set('expires_days', String(v))}
              >
                <SelectTrigger id="tk-exp" className="w-full"><SelectValue /></SelectTrigger>
                <SelectContent>
                  {EXPIRY_DAYS.map((d) => <SelectItem key={d} value={String(d)}>{d ? fmt(s.days, { days: d }) : s.never}</SelectItem>)}
                </SelectContent>
              </Select>
            </Field>
            <Field label={s.rateLimit} htmlFor="tk-rate">
              <Input id="tk-rate" type="number" min={1} max={100000} placeholder={s.unlimited} value={form.value.rate_limit} onChange={(e) => form.set('rate_limit', e.target.value)} />
              <p className="text-xs text-muted-foreground">{s.rateLimitHint}</p>
            </Field>
            <div className="grid gap-2">
              <Label className="font-normal">
                <Switch checked={scoped} onCheckedChange={setScoped} />
                {s.scoped}
              </Label>
              <p className="text-xs text-muted-foreground">{scoped ? fmt(s.scopedHint, { count: scopes.size }) : s.unscopedHint}</p>
              {scoped && (
                <div className="grid gap-2 rounded-md border p-2">
                  <Input placeholder={t.common.search} value={apiFilter} onChange={(e) => setApiFilter(e.target.value)} className="h-8" />
                  <div className="grid max-h-64 gap-1 overflow-y-auto">
                    {shown.map((a) => (
                      <Label key={a.id} className="items-start gap-2 rounded px-1 py-1 font-normal hover:bg-muted/60">
                        <Checkbox className="mt-0.5" checked={scopes.has(a.id)} onCheckedChange={(on) => toggle(a.id, on)} />
                        <span className="grid min-w-0 leading-tight">
                          <span className="truncate font-mono text-xs"><span className="text-muted-foreground">{a.method}</span> {a.path}</span>
                          <span className="truncate text-xs text-muted-foreground">{a.api_group} · {a.description}</span>
                        </span>
                      </Label>
                    ))}
                  </div>
                </div>
              )}
            </div>
          </form>
        )}
        <DialogFooter>
          {created ? (
            <Button onClick={onClose}>{s.done}</Button>
          ) : (
            <>
              <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
              <Button type="submit" form="token-form" disabled={save.isPending || !form.value.user_id || (scoped && scopes.size === 0)}>{s.create}</Button>
            </>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function Expiry({ at }: { at: string | null }) {
  const t = useT()
  const [now] = useState(() => Date.now())
  if (!at) return <Badge variant="outline">{t.apiTokens.never}</Badge>
  const expired = new Date(at).getTime() <= now
  return expired ? <Badge variant="destructive">{t.apiTokens.expired}</Badge> : <span className="text-muted-foreground">{formatTime(at)}</span>
}

export default function ApiTokensPage() {
  const t = useT()
  const s = t.apiTokens
  const can = usePermission()
  const queryClient = useQueryClient()
  const paging = usePaging(20)
  const [keyword, setKeyword] = useState('')
  const [creating, setCreating] = useState(false)
  const query = useQuery({
    queryKey: ['api-tokens', paging.page, paging.pageSize, keyword],
    queryFn: () => api.get<Page<Token>>('/api-tokens', { page: paging.page, page_size: paging.pageSize, keyword }),
    placeholderData: keepPreviousData,
  })
  const revoke = useMutation({
    mutationFn: (id: number) => api.del(`/api-tokens/${id}`),
    onSuccess: () => {
      toast.success(s.revoked)
      queryClient.invalidateQueries({ queryKey: ['api-tokens'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const columns: Column<Token>[] = [
    {
      id: 'name',
      header: s.name,
      fixed: true,
      cell: (k) => (
        <div className="grid leading-tight">
          <span className="font-medium">{k.name}</span>
          <code className="font-mono text-xs text-muted-foreground">{k.prefix}…</code>
        </div>
      ),
    },
    { id: 'user', header: s.user, cell: (k) => k.username || <span className="text-muted-foreground">–</span> },
    { id: 'expires', header: s.expires, cell: (k) => <Expiry at={k.expires_at} /> },
    {
      id: 'scope',
      header: s.scope,
      cell: (k) => (
        <div className="flex flex-wrap gap-1">
          <Badge variant={k.scopes ? 'secondary' : 'outline'}>{k.scopes ? fmt(s.scopeCount, { count: k.scopes.length }) : s.scopeAll}</Badge>
          {k.rate_limit && <Badge variant="outline">{fmt(s.perMinute, { count: k.rate_limit })}</Badge>}
        </div>
      ),
    },
    { id: 'used', header: s.lastUsed, cell: (k) => <span className="text-muted-foreground">{k.last_used_at ? formatTime(k.last_used_at) : s.unused}</span> },
    { id: 'created', header: t.common.created, cell: (k) => <span className="text-muted-foreground">{formatTime(k.created_at)}</span> },
    {
      id: 'actions',
      header: t.common.actions,
      fixed: true,
      className: 'w-24 text-right',
      cell: (k) =>
        can('system:token:delete') && (
          <div className="flex justify-end">
            <ConfirmButton title={fmt(s.revokeConfirm, { name: k.name })} onConfirm={() => revoke.mutate(k.id)} />
          </div>
        ),
    },
  ]
  return (
    <>
      <PageHeader title={s.title} description={s.description} />
      <Card>
        <CardContent>
          <DataTable
            id="api-tokens"
            columns={columns}
            rows={query.data?.list}
            rowKey={(k) => k.id}
            loading={query.isFetching}
            onRefresh={() => query.refetch()}
            pagination={paging.props(query.data?.total ?? 0)}
            filters={<SearchInput value={keyword} onChange={(k) => { paging.reset(); setKeyword(k) }} placeholder={t.common.search} />}
            actions={can('system:token:create') && <Button size="sm" onClick={() => setCreating(true)}><Plus /> {s.new}</Button>}
          />
        </CardContent>
      </Card>
      {creating && <CreateDialog onClose={() => setCreating(false)} />}
    </>
  )
}

