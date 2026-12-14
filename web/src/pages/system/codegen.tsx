import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { ArrowDown, ArrowUp, Check, Copy, Database, Eye, FileCode, FolderGit2, Plus, Trash2, Wand2, X } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { ConfirmButton, Field, PageHeader } from '@/components/common'
import { IconPicker } from '@/components/icon-picker'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Checkbox } from '@/components/ui/checkbox'
import { Input } from '@/components/ui/input'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { errorMessage } from '@/lib/queries'
import { cn } from '@/lib/utils'

const KINDS = ['string', 'text', 'int', 'big_int', 'float', 'bool', 'date', 'date_time'] as const
type Kind = (typeof KINDS)[number]

interface FieldSpec {
  name: string
  title: string
  kind: Kind
  required: boolean
  searchable: boolean
  in_list: boolean
  dict: string | null
}

interface Spec {
  name: string
  title: string
  description: string
  icon: string
  table: string | null
  id_kind: 'big_int' | 'int'
  timestamps: boolean
  fields: FieldSpec[]
}

interface Info {
  writable: boolean
  root: string | null
  generated: string[]
  installed: string[]
}

interface GeneratedFile {
  path: string
  content: string
}

const blankField = (): FieldSpec => ({ name: '', title: '', kind: 'string', required: false, searchable: false, in_list: true, dict: null })

const STARTER: Spec = {
  name: '',
  title: '',
  description: '',
  icon: 'Box',
  table: null,
  id_kind: 'big_int',
  timestamps: true,
  fields: [{ ...blankField(), name: 'name', title: 'Name', required: true, searchable: true }],
}

function CopyButton({ text }: { text: string }) {
  const t = useT()
  const [done, setDone] = useState(false)
  return (
    <Button
      variant="outline"
      size="xs"
      onClick={() => navigator.clipboard.writeText(text).then(() => { setDone(true); setTimeout(() => setDone(false), 1500) })}
    >
      {done ? <Check /> : <Copy />} {t.codegen.copy}
    </Button>
  )
}

function FieldRow({ field, index, count, onChange, onMove, onRemove, dicts }: {
  field: FieldSpec
  index: number
  count: number
  onChange: (f: FieldSpec) => void
  onMove: (to: number) => void
  onRemove: () => void
  dicts: { code: string; name: string }[]
}) {
  const t = useT()
  const set = <K extends keyof FieldSpec>(k: K, v: FieldSpec[K]) => onChange({ ...field, [k]: v })
  const text = field.kind === 'string' || field.kind === 'text'
  const kindItems = KINDS.map((k) => ({ value: k, label: t.codegen.kinds[k] }))
  const dictItems = [{ value: '', label: t.common.none }, ...dicts.map((d) => ({ value: d.code, label: `${d.name} (${d.code})` }))]
  return (
    <tr className="border-b last:border-0 [&>td]:px-1.5 [&>td]:py-1.5">
      <td className="w-8 text-center text-xs text-muted-foreground tabular-nums">{index + 1}</td>
      <td><Input className="h-8 font-mono" placeholder="title" aria-label={t.codegen.fieldName} value={field.name} onChange={(e) => set('name', e.target.value.toLowerCase().replace(/[^a-z0-9_]/g, '_'))} /></td>
      <td><Input className="h-8" aria-label={t.codegen.fieldTitle} value={field.title} onChange={(e) => set('title', e.target.value)} /></td>
      <td>
        <Select
          items={kindItems}
          value={field.kind}
          onValueChange={(v) => {
            const kind = v as Kind
            const keepText = kind === 'string' || kind === 'text'
            onChange({ ...field, kind, searchable: keepText && field.searchable, dict: kind === 'string' ? field.dict : null })
          }}
        >
          <SelectTrigger size="sm" className="w-32"><SelectValue /></SelectTrigger>
          <SelectContent>{kindItems.map((k) => <SelectItem key={k.value} value={k.value}>{k.label}</SelectItem>)}</SelectContent>
        </Select>
      </td>
      <td className="text-center"><Checkbox aria-label={t.codegen.required} checked={field.required || field.kind === 'bool'} disabled={field.kind === 'bool'} onCheckedChange={(c) => set('required', !!c)} /></td>
      <td className="text-center"><Checkbox aria-label={t.codegen.searchable} checked={field.searchable} disabled={!text} onCheckedChange={(c) => set('searchable', !!c)} /></td>
      <td className="text-center"><Checkbox aria-label={t.codegen.inList} checked={field.in_list} onCheckedChange={(c) => set('in_list', !!c)} /></td>
      <td>
        <Select items={dictItems} value={field.dict ?? ''} disabled={field.kind !== 'string'} onValueChange={(v) => set('dict', v ? String(v) : null)}>
          <SelectTrigger size="sm" className="w-36"><SelectValue /></SelectTrigger>
          <SelectContent>{dictItems.map((d) => <SelectItem key={d.value || 'none'} value={d.value}>{d.label}</SelectItem>)}</SelectContent>
        </Select>
      </td>
      <td className="w-24 text-right whitespace-nowrap">
        <Button variant="ghost" size="icon-xs" aria-label={t.codegen.moveUp} disabled={index === 0} onClick={() => onMove(index - 1)}><ArrowUp /></Button>
        <Button variant="ghost" size="icon-xs" aria-label={t.codegen.moveDown} disabled={index === count - 1} onClick={() => onMove(index + 1)}><ArrowDown /></Button>
        <Button variant="ghost" size="icon-xs" aria-label={t.common.delete} disabled={count === 1} onClick={onRemove}><X /></Button>
      </td>
    </tr>
  )
}

export default function CodegenPage() {
  const t = useT()
  const queryClient = useQueryClient()
  const [spec, setSpec] = useState<Spec>(STARTER)
  const [files, setFiles] = useState<GeneratedFile[] | null>(null)
  const { data: info } = useQuery({ queryKey: ['codegen'], queryFn: () => api.get<Info>('/codegen') })
  const { data: tables = [] } = useQuery({ queryKey: ['codegen-tables'], queryFn: () => api.get<string[]>('/codegen/tables') })
  const { data: dicts = [] } = useQuery({ queryKey: ['dicts'], queryFn: () => api.get<{ code: string; name: string }[]>('/dicts') })

  const set = <K extends keyof Spec>(k: K, v: Spec[K]) => { setSpec((s) => ({ ...s, [k]: v })); setFiles(null) }
  const setFields = (fn: (fs: FieldSpec[]) => FieldSpec[]) => { setSpec((s) => ({ ...s, fields: fn(s.fields) })); setFiles(null) }

  const importTable = useMutation({
    mutationFn: (table: string) => api.get<{ spec: Spec; skipped: string[] }>(`/codegen/tables/${encodeURIComponent(table)}`),
    onSuccess: ({ spec, skipped }) => {
      setSpec(spec)
      setFiles(null)
      toast.success(fmt(t.codegen.imported, { count: spec.fields.length }), { description: skipped.join('\n') || undefined })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const preview = useMutation({
    mutationFn: () => api.post<GeneratedFile[]>('/codegen/preview', spec),
    onSuccess: setFiles,
    onError: (e) => toast.error(errorMessage(e)),
  })
  const write = useMutation({
    mutationFn: () => api.post<string[]>('/codegen/write', spec),
    onSuccess: (paths) => {
      toast.success(fmt(t.codegen.written, { count: paths.length }), { description: t.codegen.restartHint, duration: 10_000 })
      queryClient.invalidateQueries({ queryKey: ['codegen'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const remove = useMutation({
    mutationFn: (name: string) => api.del(`/codegen/${name}`),
    onSuccess: () => {
      toast.success(t.common.deleted, { description: t.codegen.restartHint })
      queryClient.invalidateQueries({ queryKey: ['codegen'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })

  const tableItems = tables.map((name) => ({ value: name, label: name }))
  return (
    <>
      <PageHeader title={t.codegen.title} description={t.codegen.description} />
      <div className="grid gap-4">
        <Card>
          <CardContent className="flex flex-wrap items-center gap-x-6 gap-y-3 text-sm">
            <span className="flex items-center gap-2">
              <FolderGit2 className="size-4 text-muted-foreground" />
              {info?.writable ? (
                <>{t.codegen.writesTo} <code className="font-mono text-xs">{info.root}</code></>
              ) : (
                <span className="text-muted-foreground">{t.codegen.readOnly}</span>
              )}
            </span>
            {info && info.generated.length > 0 && (
              <span className="flex flex-wrap items-center gap-1.5">
                <span className="text-muted-foreground">{t.codegen.generated}:</span>
                {info.generated.map((name) => (
                  <Badge key={name} variant="outline" className="gap-1 pr-0.5 font-mono">
                    {name}
                    {!info.installed.includes(name) && <span className="text-amber-600">· {t.codegen.notBuilt}</span>}
                    <ConfirmButton
                      title={fmt(t.codegen.removeConfirm, { name })}
                      description={t.codegen.removeHint}
                      onConfirm={() => remove.mutate(name)}
                      trigger={<Button variant="ghost" size="icon-xs" className="size-5" aria-label={t.common.delete}><X /></Button>}
                    />
                  </Badge>
                ))}
              </span>
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader className="flex flex-row flex-wrap items-start justify-between gap-2">
            <div className="grid gap-1">
              <CardTitle>{t.codegen.module}</CardTitle>
              <CardDescription>{t.codegen.moduleHint}</CardDescription>
            </div>
            <Select items={tableItems} value={null} onValueChange={(v) => v && importTable.mutate(String(v))}>
              <SelectTrigger size="sm" className="w-56"><Database /> <SelectValue placeholder={t.codegen.fromTable} /></SelectTrigger>
              <SelectContent>{tableItems.map((x) => <SelectItem key={x.value} value={x.value} className="font-mono">{x.label}</SelectItem>)}</SelectContent>
            </Select>
          </CardHeader>
          <CardContent className="grid gap-4 lg:grid-cols-[1fr_1fr]">
            <div className="grid content-start gap-4 sm:grid-cols-2">
              <Field label={t.codegen.name} htmlFor="cg-name">
                <Input id="cg-name" className="font-mono" placeholder="book" value={spec.name} onChange={(e) => set('name', e.target.value.toLowerCase().replace(/[^a-z0-9_]/g, '_'))} />
              </Field>
              <Field label={t.codegen.titleLabel} htmlFor="cg-title">
                <Input id="cg-title" placeholder={t.codegen.titlePlaceholder} value={spec.title} onChange={(e) => set('title', e.target.value)} />
              </Field>
              <Field label={t.codegen.table} htmlFor="cg-table">
                <Input id="cg-table" className="font-mono" placeholder={`plugin_${spec.name || 'name'}`} value={spec.table ?? ''} onChange={(e) => set('table', e.target.value || null)} />
              </Field>
              <Field label={t.codegen.descriptionLabel} htmlFor="cg-desc">
                <Input id="cg-desc" value={spec.description} onChange={(e) => set('description', e.target.value)} />
              </Field>
              <label className="flex items-center gap-2 text-sm sm:col-span-2">
                <Checkbox checked={spec.timestamps} onCheckedChange={(c) => set('timestamps', !!c)} />
                {t.codegen.timestamps}
              </label>
            </div>
            <Field label={t.codegen.icon}>
              <IconPicker value={spec.icon} onChange={(v) => set('icon', v)} allowNone={false} />
            </Field>
          </CardContent>
        </Card>

        <Card>
          <CardHeader className="flex flex-row items-center justify-between">
            <div className="grid gap-1">
              <CardTitle>{t.codegen.fields}</CardTitle>
              <CardDescription>{t.codegen.fieldsHint}</CardDescription>
            </div>
            <Button size="sm" variant="outline" onClick={() => setFields((fs) => [...fs, blankField()])}><Plus /> {t.codegen.addField}</Button>
          </CardHeader>
          <CardContent className="overflow-x-auto">
            <table className="w-full min-w-[56rem] text-sm">
              <thead>
                <tr className="border-b text-left text-xs text-muted-foreground [&>th]:px-1.5 [&>th]:pb-2 [&>th]:font-medium">
                  <th>#</th>
                  <th>{t.codegen.fieldName}</th>
                  <th>{t.codegen.fieldTitle}</th>
                  <th>{t.codegen.kind}</th>
                  <th className="text-center">{t.codegen.required}</th>
                  <th className="text-center">{t.codegen.searchable}</th>
                  <th className="text-center">{t.codegen.inList}</th>
                  <th>{t.codegen.dict}</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {spec.fields.map((f, i) => (
                  <FieldRow
                    key={i}
                    field={f}
                    index={i}
                    count={spec.fields.length}
                    dicts={dicts}
                    onChange={(next) => setFields((fs) => fs.map((x, j) => (j === i ? next : x)))}
                    onMove={(to) => setFields((fs) => { const next = [...fs]; [next[i], next[to]] = [next[to], next[i]]; return next })}
                    onRemove={() => setFields((fs) => fs.filter((_, j) => j !== i))}
                  />
                ))}
              </tbody>
            </table>
          </CardContent>
        </Card>

        <div className="flex flex-wrap justify-end gap-2">
          <Button variant="outline" onClick={() => { setSpec(STARTER); setFiles(null) }}><Trash2 /> {t.codegen.reset}</Button>
          <Button variant="outline" disabled={preview.isPending} onClick={() => preview.mutate()}><Eye /> {t.codegen.preview}</Button>
          <ConfirmButton
            title={fmt(t.codegen.writeConfirm, { name: spec.name || '?' })}
            description={t.codegen.writeHint}
            disabled={!info?.writable || write.isPending}
            onConfirm={() => write.mutate()}
            trigger={<Button disabled={!info?.writable || write.isPending} title={info?.writable ? undefined : t.codegen.readOnly}><Wand2 /> {t.codegen.write}</Button>}
          />
        </div>

        {files && (
          <Card>
            <CardContent>
              <Tabs defaultValue={files[0]?.path}>
                <TabsList className="flex-wrap">
                  {files.map((f) => (
                    <TabsTrigger key={f.path} value={f.path} className="font-mono text-xs"><FileCode /> {f.path.split('/').slice(-2).join('/')}</TabsTrigger>
                  ))}
                </TabsList>
                {files.map((f) => (
                  <TabsContent key={f.path} value={f.path} className="grid gap-2">
                    <div className="flex items-center justify-between gap-2">
                      <code className="truncate font-mono text-xs text-muted-foreground">{f.path}</code>
                      <CopyButton text={f.content} />
                    </div>
                    <pre className={cn('max-h-[60vh] overflow-auto rounded-md border bg-muted/40 p-3 font-mono text-xs leading-relaxed')}>{f.content}</pre>
                  </TabsContent>
                ))}
              </Tabs>
            </CardContent>
          </Card>
        )}
      </div>
    </>
  )
}
