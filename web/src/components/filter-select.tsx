import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { cn } from '@/lib/utils'

const ANY = '__any__'

/** Compact filter dropdown; `value === ''` is the "all" option labelled `allLabel`. */
export function FilterSelect({
  value, onChange, options, allLabel, className,
}: {
  value: string
  onChange: (v: string) => void
  options: { value: string; label: React.ReactNode }[]
  allLabel: string
  className?: string
}) {
  const items = [{ value: ANY, label: allLabel }, ...options]
  return (
    <Select items={items} value={value || ANY} onValueChange={(v) => onChange(!v || v === ANY ? '' : String(v))}>
      <SelectTrigger className={cn('w-36', className)}><SelectValue /></SelectTrigger>
      <SelectContent>
        {items.map((o) => <SelectItem key={o.value} value={o.value}>{o.label}</SelectItem>)}
      </SelectContent>
    </Select>
  )
}
