import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { ArrowDown, ArrowUp, Download, FileDown, FileUp, Pencil, Plus, Trash2, X } from 'lucide-react'
import { useRef, useState } from 'react'
import { toast } from 'sonner'
import { ConfirmButton, Field, PageHeader } from '@/components/common'
import { type Column, DataTable, usePaging } from '@/components/data-table'
import { SearchInput } from '@/components/search-input'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Checkbox } from '@/components/ui/checkbox'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { exportInBackground } from '@/lib/exports'
import { usePermission } from '@/lib/permission'
import { errorMessage, formatTime } from '@/lib/queries'
import type { Page } from '@/lib/types'

type Op = 'eq' | 'ne' | 'like' | 'gt' | 'gte' | 'lt' | 'lte'
const OPS: { value: Op; label: string }[] = [
  { value: 'eq', label: '=' }, { value: 'ne', label: '≠' }, { value: 'like', label: 'LIKE' },
  { value: 'gt', label: '>' }, { value: 'gte', label: '≥' }, { value: 'lt', label: '<' }, { value: 'lte', label: '≤' },
]

interface ColumnMap { column: string; header: string; import: boolean }
interface Condition { column: string; op: Op; param: string }
interface Template {
  id: number
  key: string
  name: string
  table_name: string
  columns: ColumnMap[]
  conditions: Condition[]
  order_by: string | null
  import_enabled: boolean
  role_ids: number[]
  updated_at: string
}
interface ColumnInfo { name: string; ty: string; nullable: boolean }

/** A column picked for the sheet, or offered but left out. */
interface Pick extends ColumnMap { on: boolean; ty: string }

function SimpleSelect({ id, value, onChange, items, placeholder, className }: {
  id?: string; value: string; onChange: (v: string) => void; items: { value: string; label: string }[]; placeholder?: string; className?: string
}) {
  return (
    <Select items={items} value={value || null} onValueChange={(v) => onChange(String(v ?? ''))}>
      <SelectTrigger id={id} className={className ?? 'w-full'}><SelectValue placeholder={placeholder} /></SelectTrigger>
      <SelectContent>{items.map((o) => <SelectItem key={o.value} value={o.value}>{o.label}</SelectItem>)}</SelectContent>
    </Select>
  )
}

function Editor({ template, onClose }: { template: Template | null; onClose: () => void }) {
  const t = useT()
  const s = t.exportTemplates
  const queryClient = useQueryClient()
  const [key, setKey] = useState(template?.key ?? '')
  const [name, setName] = useState(template?.name ?? '')
  const [table, setTable] = useState(template?.table_name ?? '')
  const [picks, setPicks] = useState<Pick[] | null>(null)
  const [conditions, setConditions] = useState<Condition[]>(template?.conditions ?? [])
  const [order, setOrder] = useState((template?.order_by ?? '').replace(/^-/, ''))
  const [desc, setDesc] = useState(template?.order_by?.startsWith('-') ?? false)
  const [importEnabled, setImportEnabled] = useState(template?.import_enabled ?? false)
  const [roleIds, setRoleIds] = useState<number[]>(template?.role_ids ?? [])
  const roles = useQuery({ queryKey: ['roles'], queryFn: () => api.get<{ id: number; name: string }[]>('/roles') })
  const tables = useQuery({ queryKey: ['export-tables'], queryFn: () => api.get<string[]>('/export-templates/tables') })
  const columns = useQuery({
    queryKey: ['export-tables', table],
    queryFn: () => api.get<ColumnInfo[]>(`/export-templates/tables/${table}`),
    enabled: !!table,
  })
  // Chosen columns first, in template order, then the rest of the table's.
  const rows: Pick[] =
    picks ??
    (() => {
      const cols = columns.data ?? []
      const chosen = (template?.table_name === table ? template.columns : [])
        .filter((c) => cols.some((x) => x.name === c.column))
        .map((c) => ({ ...c, on: true, ty: cols.find((x) => x.name === c.column)!.ty }))
      const rest = cols
        .filter((c) => !chosen.some((x) => x.column === c.name))
        .map((c) => ({ column: c.name, header: c.name, import: c.name !== 'id', on: !template && c.name !== 'id', ty: c.ty }))
      return [...chosen, ...rest]
    })()
  const update = (i: number, patch: Partial<Pick>) => setPicks(rows.map((r, j) => (j === i ? { ...r, ...patch } : r)))
  const swap = (i: number, j: number) => {
    const next = [...rows]
    ;[next[i], next[j]] = [next[j], next[i]]
    setPicks(next)
  }
  const colItems = (columns.data ?? []).map((c) => ({ value: c.name, label: c.name }))
  const save = useMutation({
    mutationFn: () => {
      const body = {
        key, name, table_name: table,
        columns: rows.filter((r) => r.on).map(({ column, header, import: imp }) => ({ column, header, import: imp })),
        conditions: conditions.filter((c) => c.column && c.param),
        order_by: order ? `${desc ? '-' : ''}${order}` : null,
        import_enabled: importEnabled,
        role_ids: roleIds,
      }
      return template ? api.put(`/export-templates/${template.id}`, body) : api.post('/export-templates', body)
    },
    onSuccess: () => {
      toast.success(template ? t.common.updated : t.common.created_ok)
      queryClient.invalidateQueries({ queryKey: ['export-templates'] })
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-3xl">
        <DialogHeader>
          <DialogTitle>{template ? fmt(s.edit, { name: template.name }) : s.new}</DialogTitle>
          <DialogDescription>{s.editorHint}</DialogDescription>
        </DialogHeader>
        <form id="tpl-form" className="grid gap-5" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
          <div className="grid gap-4 sm:grid-cols-3">
            <Field label={s.name} htmlFor="tpl-name">
              <Input id="tpl-name" value={name} onChange={(e) => setName(e.target.value)} required />
            </Field>
            <Field label={s.key} htmlFor="tpl-key">
              <Input id="tpl-key" className="font-mono" placeholder="user-report" value={key} onChange={(e) => setKey(e.target.value)} required pattern="[A-Za-z0-9_\-]+" />
            </Field>
            <Field label={s.table} htmlFor="tpl-table">
              <SimpleSelect
                id="tpl-table"
                value={table}
                onChange={(v) => { setTable(v); setPicks(null); setConditions([]); setOrder('') }}
                items={(tables.data ?? []).map((n) => ({ value: n, label: n }))}
                placeholder={t.common.select}
              />
            </Field>
          </div>

          {table && (
            <div className="grid gap-2">
              <Label>{s.columns}</Label>
              <div className="overflow-hidden rounded-md border">
                <div className="grid grid-cols-[2rem_minmax(0,1fr)_minmax(0,1.3fr)_4.5rem_4rem] items-center gap-2 border-b bg-muted/50 px-2 py-1.5 text-xs font-medium text-muted-foreground">
                  <span />
                  <span>{s.column}</span>
                  <span>{s.header}</span>
                  <span>{s.importCol}</span>
                  <span />
                </div>
                <div className="max-h-72 overflow-y-auto">
                  {rows.map((r, i) => (
                    <div key={r.column} className="grid grid-cols-[2rem_minmax(0,1fr)_minmax(0,1.3fr)_4.5rem_4rem] items-center gap-2 border-b px-2 py-1 last:border-b-0">
                      <Checkbox checked={r.on} onCheckedChange={(on) => update(i, { on: !!on })} aria-label={r.column} />
                      <div className="grid min-w-0 leading-tight">
                        <code className="truncate font-mono text-xs">{r.column}</code>
                        <span className="truncate text-[11px] text-muted-foreground">{r.ty}</span>
                      </div>
                      <Input className="h-7" value={r.header} disabled={!r.on} onChange={(e) => update(i, { header: e.target.value })} />
                      <Checkbox checked={r.import} disabled={!r.on || !importEnabled} onCheckedChange={(v) => update(i, { import: !!v })} aria-label={s.importCol} />
                      <div className="flex justify-end">
                        <Button type="button" variant="ghost" size="icon-xs" disabled={i === 0} onClick={() => swap(i, i - 1)} aria-label={s.up}><ArrowUp /></Button>
                        <Button type="button" variant="ghost" size="icon-xs" disabled={i === rows.length - 1} onClick={() => swap(i, i + 1)} aria-label={s.down}><ArrowDown /></Button>
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            </div>
          )}

          {table && (
            <div className="grid gap-2">
              <div className="flex items-center justify-between">
                <Label>{s.conditions}</Label>
                <Button type="button" variant="ghost" size="sm" onClick={() => setConditions([...conditions, { column: '', op: 'eq', param: '' }])}>
                  <Plus /> {s.addCondition}
                </Button>
              </div>
              {conditions.length === 0 && <p className="text-xs text-muted-foreground">{s.noConditions}</p>}
              {conditions.map((c, i) => {
                const set = (patch: Partial<Condition>) => setConditions(conditions.map((x, j) => (j === i ? { ...x, ...patch } : x)))
                return (
                  <div key={i} className="grid grid-cols-[minmax(0,1fr)_6rem_minmax(0,1fr)_2rem] items-center gap-2">
                    <SimpleSelect value={c.column} onChange={(column) => set({ column, param: c.param || column })} items={colItems} placeholder={s.column} />
                    <SimpleSelect value={c.op} onChange={(op) => set({ op: op as Op })} items={OPS} />
                    <Input className="font-mono" placeholder={s.param} value={c.param} onChange={(e) => set({ param: e.target.value })} />
                    <Button type="button" variant="ghost" size="icon-sm" onClick={() => setConditions(conditions.filter((_, j) => j !== i))} aria-label={t.common.delete}><X /></Button>
                  </div>
                )
              })}
            </div>
          )}

          {table && (
            <div className="grid gap-4 sm:grid-cols-2">
              <Field label={s.orderBy} htmlFor="tpl-order">
                <div className="flex gap-2">
                  <SimpleSelect id="tpl-order" value={order} onChange={setOrder} items={colItems} placeholder={s.noOrder} />
                  <Button type="button" variant="outline" size="icon" onClick={() => setDesc(!desc)} disabled={!order} title={desc ? s.desc : s.asc} aria-label={desc ? s.desc : s.asc}>
                    {desc ? <ArrowDown /> : <ArrowUp />}
                  </Button>
                </div>
              </Field>
              <div className="grid gap-2">
                <Label htmlFor="tpl-import">{s.allowImport}</Label>
                <div className="flex h-9 items-center gap-3">
                  <Switch id="tpl-import" checked={importEnabled} onCheckedChange={setImportEnabled} />
                  <span className="text-xs text-muted-foreground">{s.allowImportHint}</span>
                </div>
              </div>
            </div>
          )}
          <Field label={s.roles}>
            <div className="grid gap-2">
              <div className="flex flex-wrap gap-4">
                {(roles.data ?? []).map((r) => (
                  <Label key={r.id} className="font-normal">
                    <Checkbox
                      checked={roleIds.includes(r.id)}
                      onCheckedChange={(on) => setRoleIds(on ? [...roleIds, r.id] : roleIds.filter((x) => x !== r.id))}
                    />
                    {r.name}
                  </Label>
                ))}
              </div>
              <span className="text-xs text-muted-foreground">{s.rolesHint}</span>
            </div>
          </Field>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
          <Button type="submit" form="tpl-form" disabled={save.isPending || !table || !rows.some((r) => r.on)}>{t.common.save}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function ExportDialog({ template, onClose }: { template: Template; onClose: () => void }) {
  const t = useT()
  const s = t.exportTemplates
  const [values, setValues] = useState<Record<string, string>>({})
  const [busy, setBusy] = useState(false)
  const params = [...new Set(template.conditions.map((c) => c.param))]
  const run = async () => {
    setBusy(true)
    await exportInBackground(`/export-templates/${template.key}/export`, values)
    onClose()
  }
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-sm">
        <DialogHeader>
          <DialogTitle>{fmt(s.exportTitle, { name: template.name })}</DialogTitle>
          <DialogDescription>{s.exportHint}</DialogDescription>
        </DialogHeader>
        <form id="export-form" className="grid gap-3" onSubmit={(e) => { e.preventDefault(); run() }}>
          {params.map((p) => {
            const c = template.conditions.find((x) => x.param === p)!
            return (
              <Field key={p} label={`${c.column} ${OPS.find((o) => o.value === c.op)?.label}`} htmlFor={`p-${p}`}>
                <Input id={`p-${p}`} className="font-mono" placeholder={p} value={values[p] ?? ''} onChange={(e) => setValues({ ...values, [p]: e.target.value })} />
              </Field>
            )
          })}
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
          <Button type="submit" form="export-form" disabled={busy}><Download /> {t.common.export}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default function ExportTemplatesPage() {
  const t = useT()
  const s = t.exportTemplates
  const can = usePermission()
  const queryClient = useQueryClient()
  const paging = usePaging(20)
  const [keyword, setKeyword] = useState('')
  const [selected, setSelected] = useState<Set<number | string>>(new Set())
  const [editing, setEditing] = useState<{ template: Template | null } | null>(null)
  const [exporting, setExporting] = useState<Template | null>(null)
  const importing = useRef<Template | null>(null)
  const file = useRef<HTMLInputElement>(null)
  const query = useQuery({
    queryKey: ['export-templates', paging.page, paging.pageSize, keyword],
    queryFn: () => api.get<Page<Template>>('/export-templates', { page: paging.page, page_size: paging.pageSize, keyword }),
    placeholderData: keepPreviousData,
  })
  const remove = useMutation({
    mutationFn: (ids: number[]) => api.del('/export-templates', { ids }),
    onSuccess: () => {
      toast.success(t.common.deleted)
      setSelected(new Set())
      queryClient.invalidateQueries({ queryKey: ['export-templates'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const upload = useMutation({
    mutationFn: ({ tpl, f }: { tpl: Template; f: File }) => api.upload<{ imported: number }>(`/export-templates/${tpl.key}/import`, [f]),
    onSuccess: (r) => toast.success(fmt(s.imported, { count: r.imported })),
    onError: (e) => toast.error(errorMessage(e)),
  })
  const download = async (tpl: Template, kind: 'export' | 'sample') => {
    if (kind === 'export' && tpl.conditions.length) return setExporting(tpl)
    if (kind === 'export') return exportInBackground(`/export-templates/${tpl.key}/export`)
    try {
      await api.download(`/export-templates/${tpl.key}/sample`)
    } catch (e) {
      toast.error(errorMessage(e))
    }
  }
  const columns: Column<Template>[] = [
    {
      id: 'name',
      header: s.name,
      fixed: true,
      cell: (r) => (
        <div className="grid leading-tight">
          <span className="font-medium">{r.name}</span>
          <code className="font-mono text-xs text-muted-foreground">{r.key}</code>
        </div>
      ),
    },
    { id: 'table', header: s.table, cell: (r) => <code className="font-mono text-xs">{r.table_name}</code> },
    { id: 'columns', header: s.columns, cell: (r) => <span className="line-clamp-1 max-w-72 text-muted-foreground">{r.columns.map((c) => c.header).join(' · ')}</span> },
    { id: 'import', header: s.importCol, cell: (r) => (r.import_enabled ? <Badge variant="secondary">{s.importOn}</Badge> : <Badge variant="outline">{s.importOff}</Badge>) },
    { id: 'updated', header: t.common.modified, cell: (r) => <span className="text-muted-foreground">{formatTime(r.updated_at)}</span> },
    {
      id: 'actions',
      header: t.common.actions,
      fixed: true,
      className: 'w-40 text-right',
      cell: (r) => (
        <div className="flex justify-end">
          <Button variant="ghost" size="icon-sm" title={t.common.export} aria-label={t.common.export} onClick={() => download(r, 'export')}><FileDown /></Button>
          {r.import_enabled && (
            <>
              <Button variant="ghost" size="icon-sm" title={s.sample} aria-label={s.sample} onClick={() => download(r, 'sample')}><Download /></Button>
              <Button variant="ghost" size="icon-sm" title={s.import} aria-label={s.import} disabled={upload.isPending} onClick={() => { importing.current = r; file.current?.click() }}><FileUp /></Button>
            </>
          )}
          {can('system:export-template:edit') && (
            <Button variant="ghost" size="icon-sm" title={t.common.edit} aria-label={t.common.edit} onClick={() => setEditing({ template: r })}><Pencil /></Button>
          )}
          {can('system:export-template:delete') && <ConfirmButton title={fmt(s.deleteConfirm, { name: r.name })} onConfirm={() => remove.mutate([r.id])} />}
        </div>
      ),
    },
  ]
  return (
    <>
      <PageHeader title={s.title} description={s.description} />
      <input
        ref={file}
        type="file"
        accept=".xlsx,.xls,.ods"
        hidden
        onChange={(e) => {
          const f = e.target.files?.[0]
          if (f && importing.current) upload.mutate({ tpl: importing.current, f })
          e.target.value = ''
        }}
      />
      <Card>
        <CardContent>
          <DataTable
            id="export-templates"
            columns={columns}
            rows={query.data?.list}
            rowKey={(r) => r.id}
            loading={query.isFetching}
            onRefresh={() => query.refetch()}
            pagination={paging.props(query.data?.total ?? 0)}
            selection={can('system:export-template:delete') ? { selected, onChange: setSelected } : undefined}
            filters={<SearchInput value={keyword} onChange={(k) => { paging.reset(); setKeyword(k) }} placeholder={t.common.search} />}
            actions={can('system:export-template:create') && <Button size="sm" onClick={() => setEditing({ template: null })}><Plus /> {s.new}</Button>}
            batchActions={
              <ConfirmButton
                title={fmt(t.common.batchDeleteConfirm, { count: selected.size })}
                onConfirm={() => remove.mutate([...selected] as number[])}
                trigger={<Button variant="ghost" size="sm" className="text-destructive"><Trash2 /> {t.common.batchDelete}</Button>}
              />
            }
          />
        </CardContent>
      </Card>
      {editing && <Editor template={editing.template} onClose={() => setEditing(null)} />}
      {exporting && <ExportDialog template={exporting} onClose={() => setExporting(null)} />}
    </>
  )
}
