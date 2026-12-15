import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Plus, RotateCcw, Save, Trash2, TriangleAlert } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Sheet, SheetContent, SheetDescription, SheetFooter, SheetHeader, SheetTitle } from '@/components/ui/sheet'
import { Tabs, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { Textarea } from '@/components/ui/textarea'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { errorMessage } from '@/lib/queries'

interface TemplateInfo {
  name: string
  builtin: string
  custom: string | null
  placeholders: string[]
  missing: string[]
  unknown: string[]
}

function Editor({ info, writable }: { info: TemplateInfo; writable: boolean }) {
  const t = useT()
  const s = t.codegenTemplates
  const queryClient = useQueryClient()
  const [text, setText] = useState(info.custom ?? info.builtin)
  const done = (r: TemplateInfo) => {
    queryClient.setQueryData<TemplateInfo[]>(['codegen-templates'], (list) => list?.map((x) => (x.name === r.name ? r : x)))
    setText(r.custom ?? r.builtin)
  }
  const save = useMutation({
    mutationFn: () => api.put<TemplateInfo>(`/codegen/templates/${info.name}`, { content: text }),
    onSuccess: (r) => { toast.success(s.saved); done(r) },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const reset = useMutation({
    mutationFn: () => api.del<TemplateInfo>(`/codegen/templates/${info.name}`),
    onSuccess: (r) => { toast.success(s.restored); done(r) },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const used = info.placeholders.filter((p) => text.includes(p))
  return (
    <div className="grid min-h-0 flex-1 grid-rows-[auto_minmax(0,1fr)_auto] gap-3 px-4">
      <div className="flex flex-wrap items-center gap-1.5 text-xs">
        <span className="mr-1 text-muted-foreground">{s.placeholders}</span>
        {info.placeholders.map((p) => (
          <Badge key={p} variant={used.includes(p) ? 'secondary' : 'outline'} className="font-mono text-[10px]" title={used.includes(p) ? undefined : s.unused}>
            {p}
          </Badge>
        ))}
      </div>
      <Textarea
        value={text}
        onChange={(e) => setText(e.target.value)}
        spellCheck={false}
        readOnly={!writable}
        wrap="off"
        className="h-full min-h-80 resize-none overflow-auto font-mono text-xs leading-relaxed whitespace-pre [field-sizing:fixed]"
      />
      {(info.missing.length > 0 || info.unknown.length > 0) && (
        <p className="flex items-start gap-2 text-xs text-amber-600 dark:text-amber-400">
          <TriangleAlert className="mt-0.5 size-3.5 shrink-0" />
          <span>
            {info.missing.length > 0 && fmt(s.missing, { list: info.missing.join(' ') })}{' '}
            {info.unknown.length > 0 && fmt(s.unknown, { list: info.unknown.join(' ') })}
          </span>
        </p>
      )}
      <SheetFooter className="flex-row items-center justify-between px-0">
        <span className="text-xs text-muted-foreground">{info.custom === null ? s.usingBuiltin : s.usingCustom}</span>
        {writable && (
          <div className="flex gap-2">
            <Button variant="outline" disabled={info.custom === null || reset.isPending} onClick={() => reset.mutate()}><RotateCcw /> {s.restore}</Button>
            <Button disabled={save.isPending || text === (info.custom ?? info.builtin)} onClick={() => save.mutate()}><Save /> {t.common.save}</Button>
          </div>
        )}
      </SheetFooter>
    </div>
  )
}

interface Extra { id: string; target: string; content: string }
interface ExtrasInfo { list: Extra[]; placeholders: string[]; roots: string[] }

const EXTRA_TAB = '+extra'
const NEW_EXTRA = { id: '', target: 'web/src/pages/plugins/__NAME__/', content: '' }

/** Templates for more files per feature (`server/codegen-templates/extra/`). */
function Extras({ writable }: { writable: boolean }) {
  const t = useT()
  const s = t.codegenTemplates
  const queryClient = useQueryClient()
  const { data } = useQuery({ queryKey: ['codegen-extras'], queryFn: () => api.get<ExtrasInfo>('/codegen/extra-templates') })
  const [picked, setPicked] = useState<string | null>(null)
  const current = data?.list.find((x) => x.id === picked)
  const [draft, setDraft] = useState<Extra>(NEW_EXTRA)
  const pick = (x: Extra | null) => {
    setPicked(x?.id ?? null)
    setDraft(x ?? NEW_EXTRA)
  }
  const done = (r: ExtrasInfo, msg: string) => {
    toast.success(msg)
    queryClient.setQueryData(['codegen-extras'], r)
  }
  const save = useMutation({
    mutationFn: () => api.put<ExtrasInfo>(`/codegen/extra-templates/${encodeURIComponent(draft.id)}`, { target: draft.target, content: draft.content }),
    onSuccess: (r) => { done(r, s.saved); setPicked(draft.id) },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const remove = useMutation({
    mutationFn: () => api.del<ExtrasInfo>(`/codegen/extra-templates/${encodeURIComponent(draft.id)}`),
    onSuccess: (r) => { done(r, t.common.deleted); pick(null) },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <div className="grid min-h-0 flex-1 grid-cols-[12rem_minmax(0,1fr)] gap-4 px-4 pb-4">
      <div className="flex flex-col gap-1 overflow-y-auto">
        {writable && (
          <Button variant="outline" size="sm" className="mb-2 justify-start" onClick={() => pick(null)}><Plus /> {s.newExtra}</Button>
        )}
        {data?.list.map((x) => (
          <button
            key={x.id}
            type="button"
            onClick={() => pick(x)}
            className={`truncate rounded-md px-2 py-1.5 text-left font-mono text-xs hover:bg-muted ${picked === x.id ? 'bg-muted font-medium' : ''}`}
            title={x.target}
          >
            {x.id}
          </button>
        ))}
        {data && data.list.length === 0 && <p className="px-2 text-xs text-muted-foreground">{s.noExtras}</p>}
      </div>
      <div className="grid min-h-0 grid-rows-[auto_auto_auto_minmax(0,1fr)_auto] gap-3">
        <p className="text-xs text-muted-foreground">{fmt(s.extraHint, { roots: (data?.roots ?? []).join('  ') })}</p>
        <div className="grid gap-3 sm:grid-cols-[12rem_minmax(0,1fr)]">
          <div className="grid gap-1.5">
            <Label htmlFor="extra-id">{s.extraId}</Label>
            <Input id="extra-id" className="font-mono text-xs" value={draft.id} disabled={!!current || !writable} placeholder="api-client" onChange={(e) => setDraft({ ...draft, id: e.target.value })} />
          </div>
          <div className="grid gap-1.5">
            <Label htmlFor="extra-target">{s.extraTarget}</Label>
            <Input id="extra-target" className="font-mono text-xs" value={draft.target} readOnly={!writable} onChange={(e) => setDraft({ ...draft, target: e.target.value })} />
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-1.5 text-xs">
          <span className="mr-1 text-muted-foreground">{s.placeholders}</span>
          {(data?.placeholders ?? []).map((p) => (
            <Badge key={p} variant={draft.content.includes(p) ? 'secondary' : 'outline'} className="font-mono text-[10px]">{p}</Badge>
          ))}
        </div>
        <Textarea
          value={draft.content}
          onChange={(e) => setDraft({ ...draft, content: e.target.value })}
          spellCheck={false}
          readOnly={!writable}
          wrap="off"
          className="h-full min-h-64 resize-none overflow-auto font-mono text-xs leading-relaxed whitespace-pre [field-sizing:fixed]"
        />
        {writable && (
          <SheetFooter className="flex-row justify-end gap-2 px-0">
            {current && <Button variant="outline" className="text-destructive" disabled={remove.isPending} onClick={() => remove.mutate()}><Trash2 /> {t.common.delete}</Button>}
            <Button disabled={save.isPending || !draft.id || !draft.target} onClick={() => save.mutate()}><Save /> {t.common.save}</Button>
          </SheetFooter>
        )}
      </div>
    </div>
  )
}

/** The generator's templates, editable per checkout (`server/codegen-templates/`). */
export function CodegenTemplates({ writable, onClose }: { writable: boolean; onClose: () => void }) {
  const t = useT()
  const s = t.codegenTemplates
  const { data } = useQuery({ queryKey: ['codegen-templates'], queryFn: () => api.get<TemplateInfo[]>('/codegen/templates') })
  const [current, setCurrent] = useState('page.tsx.tpl')
  const info = data?.find((x) => x.name === current)
  return (
    <Sheet open onOpenChange={(open) => !open && onClose()}>
      <SheetContent className="flex w-full flex-col gap-3 sm:max-w-4xl">
        <SheetHeader>
          <SheetTitle>{s.title}</SheetTitle>
          <SheetDescription>{writable ? s.description : s.readOnly}</SheetDescription>
        </SheetHeader>
        <div className="px-4">
          <Tabs value={current} onValueChange={(v) => setCurrent(String(v))}>
            <TabsList>
              {(data ?? []).map((x) => (
                <TabsTrigger key={x.name} value={x.name} className="font-mono text-xs">
                  {x.name}
                  {x.custom !== null && <span className="size-1.5 rounded-full bg-primary" aria-label={s.usingCustom} />}
                </TabsTrigger>
              ))}
              <TabsTrigger value={EXTRA_TAB} className="text-xs">{s.extraTab}</TabsTrigger>
            </TabsList>
          </Tabs>
        </div>
        {current === EXTRA_TAB ? <Extras writable={writable} /> : info && <Editor key={info.name} info={info} writable={writable} />}
      </SheetContent>
    </Sheet>
  )
}
