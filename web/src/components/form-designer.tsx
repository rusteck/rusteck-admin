import { useQuery } from '@tanstack/react-query'
import {
  AlignLeft, ArrowDown, ArrowUp, Calendar, CalendarClock, CheckSquare, ChevronDownSquare, CircleDot, Copy, Hash, Heading,
  Mail, Phone, Plus, ToggleLeft, Trash2, Type, X,
} from 'lucide-react'
import { useState } from 'react'
import { Field } from '@/components/common'
import { type Choice, type FieldKind, type FormField, type FormSchema, FormRenderer, hasChoices, initialAnswer } from '@/components/form-renderer'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Tabs, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { useT } from '@/i18n'
import { api } from '@/lib/api'
import { cn } from '@/lib/utils'

export const PALETTE: { kind: FieldKind; icon: typeof Type }[] = [
  { kind: 'text', icon: Type },
  { kind: 'textarea', icon: AlignLeft },
  { kind: 'number', icon: Hash },
  { kind: 'email', icon: Mail },
  { kind: 'phone', icon: Phone },
  { kind: 'select', icon: ChevronDownSquare },
  { kind: 'radio', icon: CircleDot },
  { kind: 'checkbox', icon: CheckSquare },
  { kind: 'switch', icon: ToggleLeft },
  { kind: 'date', icon: Calendar },
  { kind: 'datetime', icon: CalendarClock },
  { kind: 'section', icon: Heading },
]

/** A new field of `kind`, named so it doesn't clash with `taken`. */
function newField(kind: FieldKind, label: string, taken: string[]): FormField {
  let n = 1
  while (taken.includes(`${kind}_${n}`)) n++
  const f: FormField = { kind, name: kind === 'section' ? '' : `${kind}_${n}`, label, required: false, width: 'full' }
  if (hasChoices(kind)) f.options = [{ label: 'A', value: 'a' }, { label: 'B', value: 'b' }]
  return f
}

function Properties({ field, onChange, onRemove, onMove, onCopy, index, count }: {
  field: FormField; onChange: (f: FormField) => void; onRemove: () => void; onMove: (d: -1 | 1) => void; onCopy: () => void; index: number; count: number
}) {
  const t = useT()
  const s = t.forms
  const { data: dicts = [] } = useQuery({ queryKey: ['dicts'], queryFn: () => api.get<{ code: string; name: string }[]>('/dicts') })
  const set = <K extends keyof FormField>(k: K, v: FormField[K]) => onChange({ ...field, [k]: v })
  const options = field.options ?? []
  const setOption = (i: number, patch: Partial<Choice>) => set('options', options.map((o, j) => (j === i ? { ...o, ...patch } : o)))
  const isSection = field.kind === 'section'
  const bounded = field.kind === 'number' || field.kind === 'text' || field.kind === 'textarea' || field.kind === 'checkbox'
  return (
    <div className="grid content-start gap-4">
      <div className="flex items-center justify-between">
        <span className="text-sm font-medium">{s.kinds[field.kind]}</span>
        <div className="flex">
          <Button variant="ghost" size="icon-sm" disabled={index === 0} onClick={() => onMove(-1)} aria-label={s.up} title={s.up}><ArrowUp /></Button>
          <Button variant="ghost" size="icon-sm" disabled={index === count - 1} onClick={() => onMove(1)} aria-label={s.down} title={s.down}><ArrowDown /></Button>
          <Button variant="ghost" size="icon-sm" onClick={onCopy} aria-label={s.duplicate} title={s.duplicate}><Copy /></Button>
          <Button variant="ghost" size="icon-sm" className="text-destructive" onClick={onRemove} aria-label={t.common.delete} title={t.common.delete}><Trash2 /></Button>
        </div>
      </div>
      <Field label={isSection ? s.heading : s.label} htmlFor="fp-label">
        <Input id="fp-label" value={field.label} onChange={(e) => set('label', e.target.value)} />
      </Field>
      {!isSection && (
        <Field label={s.name} htmlFor="fp-name">
          <Input id="fp-name" className="font-mono" value={field.name} onChange={(e) => set('name', e.target.value.toLowerCase().replace(/[^a-z0-9_]/g, '_'))} />
        </Field>
      )}
      <Field label={isSection ? s.text : s.help} htmlFor="fp-help">
        <Input id="fp-help" value={field.help ?? ''} onChange={(e) => set('help', e.target.value || null)} />
      </Field>
      {!isSection && (
        <>
          {!['switch', 'radio', 'checkbox', 'date', 'datetime'].includes(field.kind) && (
            <Field label={s.placeholder} htmlFor="fp-ph">
              <Input id="fp-ph" value={field.placeholder ?? ''} onChange={(e) => set('placeholder', e.target.value || null)} />
            </Field>
          )}
          <div className="flex flex-wrap items-center justify-between gap-3">
            <Label className="font-normal">
              <Checkbox checked={!!field.required} onCheckedChange={(v) => set('required', !!v)} /> {s.required}
            </Label>
            <ToggleGroup value={[field.width ?? 'full']} onValueChange={(v) => v[0] && set('width', v[0] as 'full' | 'half')} variant="outline" size="sm">
              <ToggleGroupItem value="full">{s.full}</ToggleGroupItem>
              <ToggleGroupItem value="half">{s.half}</ToggleGroupItem>
            </ToggleGroup>
          </div>
          {bounded && (
            <div className="grid grid-cols-2 gap-3">
              <Field label={field.kind === 'number' ? s.min : field.kind === 'checkbox' ? s.minPicks : s.minLength} htmlFor="fp-min">
                <Input id="fp-min" type="number" value={field.min ?? ''} onChange={(e) => set('min', e.target.value === '' ? null : Number(e.target.value))} />
              </Field>
              <Field label={field.kind === 'number' ? s.max : field.kind === 'checkbox' ? s.maxPicks : s.maxLength} htmlFor="fp-max">
                <Input id="fp-max" type="number" value={field.max ?? ''} onChange={(e) => set('max', e.target.value === '' ? null : Number(e.target.value))} />
              </Field>
            </div>
          )}
          {hasChoices(field.kind) && (
            <div className="grid gap-2">
              <Label>{s.choices}</Label>
              <Select
                items={[{ value: '', label: s.ownChoices }, ...dicts.map((d) => ({ value: d.code, label: `${d.name} (${d.code})` }))]}
                value={field.dict ?? ''}
                onValueChange={(v) => set('dict', v ? String(v) : null)}
              >
                <SelectTrigger className="w-full"><SelectValue /></SelectTrigger>
                <SelectContent>
                  <SelectItem value="">{s.ownChoices}</SelectItem>
                  {dicts.map((d) => <SelectItem key={d.code} value={d.code}>{d.name} ({d.code})</SelectItem>)}
                </SelectContent>
              </Select>
              {!field.dict && (
                <div className="grid gap-1.5">
                  {options.map((o, i) => (
                    <div key={i} className="flex gap-1.5">
                      <Input value={o.label} placeholder={s.choiceLabel} onChange={(e) => setOption(i, { label: e.target.value })} className="h-8" />
                      <Input value={o.value} placeholder={s.choiceValue} onChange={(e) => setOption(i, { value: e.target.value })} className="h-8 w-24 font-mono" />
                      <Button variant="ghost" size="icon-sm" onClick={() => set('options', options.filter((_, j) => j !== i))} aria-label={t.common.delete}><X /></Button>
                    </div>
                  ))}
                  <Button variant="outline" size="sm" onClick={() => set('options', [...options, { label: '', value: `${options.length + 1}` }])}><Plus /> {s.addChoice}</Button>
                </div>
              )}
            </div>
          )}
        </>
      )}
    </div>
  )
}

/** Palette, canvas and properties: the form designer. */
export function FormDesigner({ schema, onChange }: { schema: FormSchema; onChange: (s: FormSchema) => void }) {
  const t = useT()
  const s = t.forms
  const [selected, setSelected] = useState<number | null>(schema.fields.length ? 0 : null)
  const [view, setView] = useState<'design' | 'preview' | 'json'>('design')
  const [answer, setAnswer] = useState(() => initialAnswer(schema))
  const [dragOver, setDragOver] = useState<number | null>(null)
  const fields = schema.fields
  const setFields = (next: FormField[]) => onChange({ ...schema, fields: next })
  const add = (kind: FieldKind, at = selected === null ? fields.length : selected + 1) => {
    const f = newField(kind, s.kinds[kind], fields.map((x) => x.name))
    setFields([...fields.slice(0, at), f, ...fields.slice(at)])
    setSelected(at)
  }
  const move = (from: number, to: number) => {
    if (to < 0 || to >= fields.length || from === to) return
    const next = [...fields]
    const [f] = next.splice(from, 1)
    next.splice(to, 0, f)
    setFields(next)
    setSelected(to)
  }
  const drop = (e: React.DragEvent, at: number) => {
    e.preventDefault()
    setDragOver(null)
    const kind = e.dataTransfer.getData('application/x-form-kind') as FieldKind
    const from = e.dataTransfer.getData('application/x-form-index')
    if (kind) add(kind, at)
    else if (from !== '') move(Number(from), at > Number(from) ? at - 1 : at)
  }
  return (
    <div className="grid min-h-0 flex-1 gap-3">
      <Tabs value={view} onValueChange={(v) => setView(v as typeof view)}>
        <TabsList>
          <TabsTrigger value="design">{s.design}</TabsTrigger>
          <TabsTrigger value="preview">{s.preview}</TabsTrigger>
          <TabsTrigger value="json">JSON</TabsTrigger>
        </TabsList>
      </Tabs>
      {view === 'preview' && (
        <div className="mx-auto w-full max-w-2xl rounded-lg border p-6">
          <FormRenderer schema={schema} value={answer} onChange={setAnswer} idPrefix="pv" />
        </div>
      )}
      {view === 'json' && <pre className="max-h-[60vh] overflow-auto rounded-md bg-muted p-3 font-mono text-xs">{JSON.stringify(schema, null, 2)}</pre>}
      {view === 'design' && (
        <div className="grid min-h-0 gap-4 lg:grid-cols-[10rem_minmax(0,1fr)_18rem]">
          <div className="grid content-start gap-1">
            <p className="mb-1 text-xs text-muted-foreground">{s.paletteHint}</p>
            {PALETTE.map(({ kind, icon: Icon }) => (
              <button
                key={kind}
                type="button"
                draggable
                onDragStart={(e) => e.dataTransfer.setData('application/x-form-kind', kind)}
                onClick={() => add(kind)}
                className="flex items-center gap-2 rounded-md border bg-background px-2 py-1.5 text-left text-sm hover:border-primary hover:text-primary"
              >
                <Icon className="size-4 text-muted-foreground" /> {s.kinds[kind]}
              </button>
            ))}
          </div>
          <div
            className="min-h-80 rounded-lg border border-dashed p-3"
            onDragOver={(e) => { e.preventDefault(); if (!fields.length) setDragOver(0) }}
            onDrop={(e) => drop(e, fields.length)}
          >
            {fields.length === 0 && <p className="grid h-72 place-items-center text-sm text-muted-foreground">{s.emptyCanvas}</p>}
            <div className="grid grid-cols-2 gap-x-3 gap-y-1">
              {fields.map((f, i) => (
                <div
                  key={i}
                  draggable
                  onDragStart={(e) => e.dataTransfer.setData('application/x-form-index', String(i))}
                  onDragOver={(e) => { e.preventDefault(); e.stopPropagation(); setDragOver(i) }}
                  onDragLeave={() => setDragOver(null)}
                  onDrop={(e) => { e.stopPropagation(); drop(e, i) }}
                  className={cn(
                    f.width === 'half' && f.kind !== 'section' ? 'col-span-2 sm:col-span-1' : 'col-span-2',
                    'border-t-2 border-transparent',
                    dragOver === i && 'border-primary',
                  )}
                >
                  <div>
                    <FormRenderer schema={{ fields: [{ ...f, width: 'full' }] }} value={answer} onChange={setAnswer} selected={selected === i ? 0 : null} onSelect={() => setSelected(i)} idPrefix={`cv${i}`} />
                  </div>
                </div>
              ))}
            </div>
          </div>
          <div className="rounded-lg border p-3">
            {selected !== null && fields[selected] ? (
              <Properties
                key={selected}
                field={fields[selected]}
                index={selected}
                count={fields.length}
                onChange={(f) => setFields(fields.map((x, j) => (j === selected ? f : x)))}
                onRemove={() => { setFields(fields.filter((_, j) => j !== selected)); setSelected(fields.length > 1 ? Math.max(0, selected - 1) : null) }}
                onMove={(d) => move(selected, selected + d)}
                onCopy={() => {
                  const copy = { ...fields[selected], name: fields[selected].kind === 'section' ? '' : `${fields[selected].name}_copy` }
                  setFields([...fields.slice(0, selected + 1), copy, ...fields.slice(selected + 1)])
                  setSelected(selected + 1)
                }}
              />
            ) : (
              <p className="text-sm text-muted-foreground">{s.pickField}</p>
            )}
          </div>
        </div>
      )}
    </div>
  )
}
