import { Checkbox } from '@/components/ui/checkbox'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import { Textarea } from '@/components/ui/textarea'
import { cn } from '@/lib/utils'

export type FieldKind =
  | 'text' | 'textarea' | 'number' | 'email' | 'phone'
  | 'select' | 'radio' | 'checkbox' | 'switch' | 'date' | 'datetime' | 'section'

export interface Choice { label: string; value: string }

export interface FormField {
  kind: FieldKind
  name: string
  label: string
  required?: boolean
  placeholder?: string | null
  help?: string | null
  options?: Choice[]
  dict?: string | null
  min?: number | null
  max?: number | null
  width?: 'full' | 'half' | null
  default?: unknown
}

export interface FormSchema { fields: FormField[] }

export type Answer = Record<string, unknown>

export const hasChoices = (k: FieldKind) => k === 'select' || k === 'radio' || k === 'checkbox'

/** Starting answer: each field's default. */
export function initialAnswer(schema: FormSchema): Answer {
  const out: Answer = {}
  for (const f of schema.fields) {
    if (f.kind === 'section') continue
    if (f.default !== undefined && f.default !== null && f.default !== '') out[f.name] = f.default
    else if (f.kind === 'checkbox') out[f.name] = []
    else if (f.kind === 'switch') out[f.name] = false
  }
  return out
}

function choicesOf(f: FormField, dicts: Record<string, Choice[]>): Choice[] {
  return f.dict ? dicts[f.dict] ?? [] : f.options ?? []
}

function Control({ field: f, value, onChange, dicts, id }: {
  field: FormField; value: unknown; onChange: (v: unknown) => void; dicts: Record<string, Choice[]>; id: string
}) {
  const str = value === undefined || value === null ? '' : String(value)
  const placeholder = f.placeholder ?? undefined
  switch (f.kind) {
    case 'textarea':
      return <Textarea id={id} value={str} placeholder={placeholder} onChange={(e) => onChange(e.target.value)} rows={4} />
    case 'number':
      return <Input id={id} type="number" value={str} placeholder={placeholder} min={f.min ?? undefined} max={f.max ?? undefined} onChange={(e) => onChange(e.target.value === '' ? null : Number(e.target.value))} />
    case 'email':
      return <Input id={id} type="email" value={str} placeholder={placeholder} onChange={(e) => onChange(e.target.value)} />
    case 'phone':
      return <Input id={id} type="tel" value={str} placeholder={placeholder} onChange={(e) => onChange(e.target.value)} />
    case 'date':
      return <Input id={id} type="date" value={str} onChange={(e) => onChange(e.target.value)} />
    case 'datetime':
      return <Input id={id} type="datetime-local" value={str} onChange={(e) => onChange(e.target.value)} />
    case 'switch':
      return <Switch id={id} checked={value === true} onCheckedChange={(v) => onChange(v)} />
    case 'select': {
      const items = choicesOf(f, dicts)
      return (
        <Select items={items} value={str || null} onValueChange={(v) => onChange(v ?? null)}>
          <SelectTrigger id={id} className="w-full"><SelectValue placeholder={placeholder} /></SelectTrigger>
          <SelectContent>{items.map((o) => <SelectItem key={o.value} value={o.value}>{o.label}</SelectItem>)}</SelectContent>
        </Select>
      )
    }
    case 'radio':
      return (
        <div role="radiogroup" id={id} className="flex flex-wrap gap-x-4 gap-y-2">
          {choicesOf(f, dicts).map((o) => (
            <label key={o.value} className="flex items-center gap-2 text-sm">
              <input type="radio" className="size-4 accent-primary" name={id} checked={str === o.value} onChange={() => onChange(o.value)} />
              {o.label}
            </label>
          ))}
        </div>
      )
    case 'checkbox': {
      const picked = Array.isArray(value) ? (value as string[]) : []
      return (
        <div id={id} className="flex flex-wrap gap-x-4 gap-y-2">
          {choicesOf(f, dicts).map((o) => (
            <Label key={o.value} className="font-normal">
              <Checkbox checked={picked.includes(o.value)} onCheckedChange={(on) => onChange(on ? [...picked, o.value] : picked.filter((x) => x !== o.value))} />
              {o.label}
            </Label>
          ))}
        </div>
      )
    }
    default:
      return <Input id={id} value={str} placeholder={placeholder} maxLength={f.max ?? undefined} onChange={(e) => onChange(e.target.value)} />
  }
}

/** Renders a designed form. With `onSelect`, fields are clickable (the designer's canvas). */
export function FormRenderer({ schema, value, onChange, dicts = {}, selected, onSelect, idPrefix = 'f' }: {
  schema: FormSchema
  value: Answer
  onChange: (v: Answer) => void
  dicts?: Record<string, Choice[]>
  selected?: number | null
  onSelect?: (i: number) => void
  idPrefix?: string
}) {
  return (
    <div className="grid grid-cols-2 gap-x-4 gap-y-5">
      {schema.fields.map((f, i) => {
        const span = f.width === 'half' && f.kind !== 'section' ? 'col-span-2 sm:col-span-1' : 'col-span-2'
        const id = `${idPrefix}-${f.name || i}`
        const body = f.kind === 'section' ? (
          <div className="grid gap-1 border-b pb-2">
            <h3 className="text-base font-semibold">{f.label}</h3>
            {f.help && <p className="text-sm text-muted-foreground">{f.help}</p>}
          </div>
        ) : (
          <div className="grid gap-2">
            <Label htmlFor={id}>
              {f.label}
              {f.required && <span className="text-destructive">*</span>}
            </Label>
            <Control field={f} id={id} value={value[f.name]} dicts={dicts} onChange={(v) => onChange({ ...value, [f.name]: v })} />
            {f.help && <p className="text-xs text-muted-foreground">{f.help}</p>}
          </div>
        )
        if (!onSelect) return <div key={i} className={span}>{body}</div>
        return (
          <div
            key={i}
            className={cn(span, 'cursor-pointer rounded-md p-2 outline-offset-2 transition hover:bg-muted/50', selected === i && 'bg-primary/5 outline-2 outline-primary')}
            onClickCapture={() => onSelect(i)}
          >
            {body}
          </div>
        )
      })}
    </div>
  )
}
