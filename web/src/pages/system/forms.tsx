import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { ExternalLink, FileDown, Inbox, Link2, Pencil, Plus, Trash2 } from 'lucide-react'
import { useState } from 'react'
import { Link } from 'react-router'
import { toast } from 'sonner'
import { AiButton } from '@/components/ai-button'
import { ConfirmButton, Field, PageHeader } from '@/components/common'
import { type Column, DataTable, usePaging } from '@/components/data-table'
import { FormDesigner } from '@/components/form-designer'
import type { FormField, FormSchema } from '@/components/form-renderer'
import { SearchInput } from '@/components/search-input'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Sheet, SheetContent, SheetDescription, SheetFooter, SheetHeader, SheetTitle } from '@/components/ui/sheet'
import { Switch } from '@/components/ui/switch'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { exportInBackground } from '@/lib/exports'
import { usePermission } from '@/lib/permission'
import { errorMessage, formatTime } from '@/lib/queries'
import type { Page } from '@/lib/types'

interface Form {
  id: number
  key: string
  name: string
  description: string | null
  schema: FormSchema
  enabled: boolean
  submissions: number
  updated_at: string
}

interface Submission { id: number; data: Record<string, unknown>; user_id: number; username: string; created_at: string }

const STARTER: FormSchema = {
  fields: [
    { kind: 'text', name: 'name', label: 'Name', required: true, width: 'half' },
    { kind: 'phone', name: 'phone', label: 'Phone', width: 'half' },
    { kind: 'textarea', name: 'note', label: 'Note' },
  ],
}

function Designer({ form, onClose }: { form: Form | null; onClose: () => void }) {
  const t = useT()
  const s = t.forms
  const queryClient = useQueryClient()
  const [name, setName] = useState(form?.name ?? '')
  const [key, setKey] = useState(form?.key ?? '')
  const [description, setDescription] = useState(form?.description ?? '')
  const [enabled, setEnabled] = useState(form?.enabled ?? true)
  const [schema, setSchema] = useState<FormSchema>(form?.schema ?? STARTER)
  // Bumped when a draft replaces the whole form, to reset the designer's selection.
  const [draft, setDraft] = useState(0)
  const save = useMutation({
    mutationFn: () => {
      const body = { key, name, description, enabled, schema }
      return form ? api.put(`/forms/${form.id}`, body) : api.post('/forms', body)
    },
    onSuccess: () => {
      toast.success(form ? t.common.updated : t.common.created_ok)
      queryClient.invalidateQueries({ queryKey: ['forms'] })
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Sheet open onOpenChange={(open) => !open && onClose()}>
      <SheetContent className="flex w-full flex-col gap-3 overflow-y-auto sm:max-w-6xl">
        <SheetHeader>
          <SheetTitle>{form ? fmt(s.edit, { name: form.name }) : s.new}</SheetTitle>
          <SheetDescription>{s.designerHint}</SheetDescription>
          <div>
            <AiButton<{ name: string; key: string; description: string; schema: FormSchema }>
              endpoint="/ai/forms"
              size="sm"
              title={t.ai.formTitle}
              hint={t.ai.formHint}
              placeholder={t.ai.formPlaceholder}
              onDraft={(d) => {
                setName(d.name)
                if (!form) setKey(d.key)
                setDescription(d.description)
                setSchema(d.schema)
                setDraft((n) => n + 1)
              }}
            />
          </div>
        </SheetHeader>
        <div className="grid gap-3 px-4 sm:grid-cols-[1fr_12rem_1.5fr_auto] sm:items-end">
          <Field label={s.formName} htmlFor="fm-name"><Input id="fm-name" value={name} onChange={(e) => setName(e.target.value)} /></Field>
          <Field label={s.key} htmlFor="fm-key"><Input id="fm-key" className="font-mono" placeholder="signup" value={key} onChange={(e) => setKey(e.target.value.replace(/[^A-Za-z0-9_-]/g, ''))} /></Field>
          <Field label={s.descriptionLabel} htmlFor="fm-desc"><Input id="fm-desc" value={description} onChange={(e) => setDescription(e.target.value)} /></Field>
          <Label className="h-9 font-normal"><Switch checked={enabled} onCheckedChange={setEnabled} /> {s.open}</Label>
        </div>
        <div className="flex min-h-0 flex-1 px-4">
          <FormDesigner key={draft} schema={schema} onChange={setSchema} />
        </div>
        <SheetFooter className="flex-row justify-end">
          <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
          <Button disabled={save.isPending || !name.trim() || !key} onClick={() => save.mutate()}>{t.common.save}</Button>
        </SheetFooter>
      </SheetContent>
    </Sheet>
  )
}

/** Shows an answer's value the way the form presents it. */
function show(f: FormField, v: unknown): string {
  const label = (x: unknown) => f.options?.find((o) => o.value === x)?.label ?? String(x)
  if (v === undefined || v === null) return ''
  if (Array.isArray(v)) return v.map(label).join(', ')
  if (typeof v === 'boolean') return v ? '✓' : ''
  return f.dict ? String(v) : label(v)
}

function Answers({ form, onClose }: { form: Form; onClose: () => void }) {
  const t = useT()
  const s = t.forms
  const can = usePermission()
  const queryClient = useQueryClient()
  const paging = usePaging(20)
  const [selected, setSelected] = useState<Set<number | string>>(new Set())
  const query = useQuery({
    queryKey: ['forms', form.id, 'submissions', paging.page, paging.pageSize],
    queryFn: () => api.get<Page<Submission>>(`/forms/${form.id}/submissions`, { page: paging.page, page_size: paging.pageSize }),
    placeholderData: keepPreviousData,
  })
  const remove = useMutation({
    mutationFn: (ids: number[]) => api.del(`/forms/${form.id}/submissions`, { ids }),
    onSuccess: () => {
      toast.success(t.common.deleted)
      setSelected(new Set())
      queryClient.invalidateQueries({ queryKey: ['forms'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const fields = form.schema.fields.filter((f) => f.kind !== 'section')
  const columns: Column<Submission>[] = [
    { id: 'user', header: s.user, fixed: true, cell: (r) => r.username || '–' },
    ...fields.map((f) => ({ id: `f-${f.name}`, header: f.label, cell: (r: Submission) => <span className="line-clamp-2">{show(f, r.data[f.name])}</span> })),
    { id: 'at', header: s.submittedAt, cell: (r) => <span className="text-muted-foreground">{formatTime(r.created_at)}</span> },
  ]
  return (
    <Sheet open onOpenChange={(open) => !open && onClose()}>
      <SheetContent className="flex w-full flex-col gap-3 sm:max-w-5xl">
        <SheetHeader>
          <SheetTitle>{fmt(s.answersOf, { name: form.name })}</SheetTitle>
          <SheetDescription>{fmt(s.answersCount, { count: query.data?.total ?? form.submissions })}</SheetDescription>
        </SheetHeader>
        <div className="min-h-0 flex-1 overflow-auto px-4">
          <DataTable
            id={`form-${form.id}-answers`}
            columns={columns}
            rows={query.data?.list}
            rowKey={(r) => r.id}
            loading={query.isFetching}
            onRefresh={() => query.refetch()}
            pagination={paging.props(query.data?.total ?? 0)}
            selection={can('system:form:delete') ? { selected, onChange: setSelected } : undefined}
            actions={
              <Button variant="outline" size="sm" onClick={() => exportInBackground(`/forms/${form.id}/submissions/export`)}>
                <FileDown /> {t.common.export}
              </Button>
            }
            batchActions={
              <ConfirmButton
                title={fmt(t.common.batchDeleteConfirm, { count: selected.size })}
                onConfirm={() => remove.mutate([...selected] as number[])}
                trigger={<Button variant="ghost" size="sm" className="text-destructive"><Trash2 /> {t.common.batchDelete}</Button>}
              />
            }
          />
        </div>
        <SheetFooter />
      </SheetContent>
    </Sheet>
  )
}

export default function FormsPage() {
  const t = useT()
  const s = t.forms
  const can = usePermission()
  const queryClient = useQueryClient()
  const paging = usePaging(20)
  const [keyword, setKeyword] = useState('')
  const [selected, setSelected] = useState<Set<number | string>>(new Set())
  const [editing, setEditing] = useState<{ form: Form | null } | null>(null)
  const [answers, setAnswers] = useState<Form | null>(null)
  const query = useQuery({
    queryKey: ['forms', paging.page, paging.pageSize, keyword],
    queryFn: () => api.get<Page<Form>>('/forms', { page: paging.page, page_size: paging.pageSize, keyword }),
    placeholderData: keepPreviousData,
  })
  const remove = useMutation({
    mutationFn: (ids: number[]) => api.del('/forms', { ids }),
    onSuccess: () => {
      toast.success(t.common.deleted)
      setSelected(new Set())
      queryClient.invalidateQueries({ queryKey: ['forms'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const copyLink = async (f: Form) => {
    await navigator.clipboard.writeText(`${location.origin}/f/${f.key}`)
    toast.success(s.linkCopied)
  }
  const columns: Column<Form>[] = [
    {
      id: 'name',
      header: s.formName,
      fixed: true,
      cell: (f) => (
        <div className="grid leading-tight">
          <span className="font-medium">{f.name}</span>
          <code className="font-mono text-xs text-muted-foreground">/f/{f.key}</code>
        </div>
      ),
    },
    { id: 'fields', header: s.fields, cell: (f) => f.schema.fields.filter((x) => x.kind !== 'section').length },
    { id: 'status', header: s.status, cell: (f) => (f.enabled ? <Badge variant="secondary">{s.open}</Badge> : <Badge variant="outline">{s.closed}</Badge>) },
    { id: 'answers', header: s.answers, cell: (f) => f.submissions },
    { id: 'updated', header: t.common.modified, cell: (f) => <span className="text-muted-foreground">{formatTime(f.updated_at)}</span> },
    {
      id: 'actions',
      header: t.common.actions,
      fixed: true,
      className: 'w-48 text-right',
      cell: (f) => (
        <div className="flex justify-end">
          <Button variant="ghost" size="icon-sm" title={s.fill} aria-label={s.fill} render={<Link to={`/f/${f.key}`} />}><ExternalLink /></Button>
          <Button variant="ghost" size="icon-sm" title={s.copyLink} aria-label={s.copyLink} onClick={() => copyLink(f)}><Link2 /></Button>
          {can('system:form:submissions') && (
            <Button variant="ghost" size="icon-sm" title={s.answers} aria-label={s.answers} onClick={() => setAnswers(f)}><Inbox /></Button>
          )}
          {can('system:form:edit') && (
            <Button variant="ghost" size="icon-sm" title={t.common.edit} aria-label={t.common.edit} onClick={() => setEditing({ form: f })}><Pencil /></Button>
          )}
          {can('system:form:delete') && <ConfirmButton title={fmt(s.deleteConfirm, { name: f.name })} onConfirm={() => remove.mutate([f.id])} />}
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
            id="forms"
            columns={columns}
            rows={query.data?.list}
            rowKey={(f) => f.id}
            loading={query.isFetching}
            onRefresh={() => query.refetch()}
            pagination={paging.props(query.data?.total ?? 0)}
            selection={can('system:form:delete') ? { selected, onChange: setSelected } : undefined}
            filters={<SearchInput value={keyword} onChange={(k) => { paging.reset(); setKeyword(k) }} placeholder={t.common.search} />}
            actions={can('system:form:create') && <Button size="sm" onClick={() => setEditing({ form: null })}><Plus /> {s.new}</Button>}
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
      {editing && <Designer form={editing.form} onClose={() => setEditing(null)} />}
      {answers && <Answers form={answers} onClose={() => setAnswers(null)} />}
    </>
  )
}
