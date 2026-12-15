import { ListFilter } from 'lucide-react'
import { FilterSelect } from '@/components/filter-select'
import { SearchInput } from '@/components/search-input'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { useT } from '@/i18n'
import { useDict } from '@/lib/dict'
import { useRelation } from '@/lib/record-filters'
import { cn } from '@/lib/utils'

/**
 * Filters for generated record pages (System → Code Generator). Each keeps its value as the
 * string the API takes; ranges use `<name>_from` / `<name>_to`.
 */

export function DictFilter({ code, label, value, onChange }: { code: string; label: string; value: string; onChange: (v: string) => void }) {
  const options = useDict(code).map((o) => ({ value: o.value, label: o.label }))
  return <FilterSelect value={value} onChange={onChange} allLabel={label} options={options} />
}

export function BoolFilter({ label, value, onChange }: { label: string; value: string; onChange: (v: string) => void }) {
  const t = useT()
  return <FilterSelect value={value} onChange={onChange} allLabel={label} options={[{ value: 'true', label: `${label}: ${t.common.yes}` }, { value: 'false', label: `${label}: ${t.common.no}` }]} className="w-32" />
}

export function TextFilter({ label, value, onChange }: { label: string; value: string; onChange: (v: string) => void }) {
  return <SearchInput value={value} onChange={onChange} placeholder={label} className="sm:w-40" />
}

export function RelationFilter({ source, label, value, onChange }: { source: string; label: string; value: string; onChange: (v: string) => void }) {
  const options = useRelation(source).map((o) => ({ value: String(o.value), label: o.label }))
  return <FilterSelect value={value} onChange={onChange} allLabel={label} options={options} />
}

/** A record of another plugin, by id. */
export function RelationLabel({ source, value }: { source: string; value: number | null | undefined }) {
  const found = useRelation(source).find((o) => o.value === value)
  if (value == null) return <span className="text-muted-foreground">–</span>
  return <span>{found?.label ?? `#${value}`}</span>
}

const NONE = '__none__'

export function RelationSelect({ source, value, onChange, required, id }: {
  source: string
  value: string
  onChange: (v: string) => void
  required?: boolean
  id?: string
}) {
  const t = useT()
  const options = useRelation(source)
  const items = [...(required ? [] : [{ value: NONE, label: t.common.none }]), ...options.map((o) => ({ value: String(o.value), label: o.label }))]
  return (
    <Select items={items} value={value || (required ? null : NONE)} onValueChange={(v) => onChange(!v || v === NONE ? '' : String(v))}>
      <SelectTrigger id={id} className="w-full"><SelectValue placeholder={t.common.select} /></SelectTrigger>
      <SelectContent>{items.map((o) => <SelectItem key={o.value} value={o.value}>{o.label}</SelectItem>)}</SelectContent>
    </Select>
  )
}

export function RangeFilter({ type, label, from, to, onChange }: {
  type: 'number' | 'date'
  label: string
  from: string
  to: string
  onChange: (from: string, to: string) => void
}) {
  const t = useT()
  const cls = cn('h-8', type === 'number' ? 'w-20' : 'w-34')
  return (
    <div className="flex items-center gap-1 text-sm">
      <span data-filter-label className="mr-1 whitespace-nowrap text-muted-foreground">{label}</span>
      <Input type={type} aria-label={`${label} ${t.common.from}`} className={cls} value={from} onChange={(e) => onChange(e.target.value, to)} />
      <span className="text-muted-foreground">–</span>
      <Input type={type} aria-label={`${label} ${t.common.to}`} className={cls} value={to} onChange={(e) => onChange(from, e.target.value)} />
    </div>
  )
}

/** Filters beyond the first few, behind a button that counts the ones in use. */
export function MoreFilters({ filters, keys, onClear, children }: {
  filters: Record<string, string>
  keys: string[]
  onClear: () => void
  children: React.ReactNode
}) {
  const t = useT()
  const active = new Set(keys.filter((k) => filters[k]).map((k) => k.replace(/_(from|to)$/, ''))).size
  return (
    <Popover>
      <PopoverTrigger render={<Button variant="outline" size="sm" className="h-8" />}>
        <ListFilter /> {t.common.moreFilters}
        {active > 0 && <Badge className="ml-0.5 h-4.5 min-w-4.5 rounded-full px-1 tabular-nums">{active}</Badge>}
      </PopoverTrigger>
      <PopoverContent align="start" className="w-auto min-w-72 gap-3 p-3">
        <div className="grid gap-3 [&_[data-filter-label]]:w-20 [&_[data-filter-label]]:truncate [&_[data-slot=select-trigger]]:w-full">{children}</div>
        <div className="flex justify-end border-t pt-2">
          <Button variant="ghost" size="sm" disabled={active === 0} onClick={onClear}>{t.common.reset}</Button>
        </div>
      </PopoverContent>
    </Popover>
  )
}
