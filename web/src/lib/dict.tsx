import { useQuery } from '@tanstack/react-query'
import { Badge } from '@/components/ui/badge'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { api } from '@/lib/api'
import { cn } from '@/lib/utils'

export interface DictOption {
  label: string
  value: string
  color: string | null
}

/** Tag tones a dictionary item can pick. */
export const DICT_COLORS: Record<string, string> = {
  default: 'bg-muted text-muted-foreground',
  blue: 'bg-blue-500/15 text-blue-700 dark:text-blue-300',
  green: 'bg-emerald-500/15 text-emerald-700 dark:text-emerald-300',
  amber: 'bg-amber-500/15 text-amber-700 dark:text-amber-300',
  red: 'bg-red-500/15 text-red-700 dark:text-red-300',
  rose: 'bg-rose-500/15 text-rose-700 dark:text-rose-300',
  violet: 'bg-violet-500/15 text-violet-700 dark:text-violet-300',
}

/** Enabled options of a dictionary, by code (System → Dictionaries). */
export function useDict(code: string) {
  const { data = [] } = useQuery({
    queryKey: ['dict-options', code],
    queryFn: () => api.get<DictOption[]>(`/dict-options/${code}`),
    staleTime: 60_000,
  })
  return data
}

export function ColorTag({ color, children }: { color?: string | null; children: React.ReactNode }) {
  return <Badge variant="secondary" className={cn(DICT_COLORS[color ?? 'default'] ?? DICT_COLORS.default)}>{children}</Badge>
}

/** Shows a stored value as its dictionary label, colored. */
export function DictTag({ code, value }: { code: string; value: string | number | null | undefined }) {
  const options = useDict(code)
  if (value === null || value === undefined || value === '') return <span className="text-muted-foreground">–</span>
  const option = options.find((o) => o.value === String(value))
  return <ColorTag color={option?.color}>{option?.label ?? String(value)}</ColorTag>
}

/** A select over a dictionary's options. */
export function DictSelect({
  code, value, onChange, placeholder, className,
}: { code: string; value: string; onChange: (v: string) => void; placeholder?: string; className?: string }) {
  const options = useDict(code)
  const items = options.map((o) => ({ value: o.value, label: o.label }))
  return (
    <Select items={items} value={value || null} onValueChange={(v) => onChange(v ? String(v) : '')}>
      <SelectTrigger className={cn('w-full', className)}><SelectValue placeholder={placeholder} /></SelectTrigger>
      <SelectContent>
        {options.map((o) => <SelectItem key={o.value} value={o.value}>{o.label}</SelectItem>)}
      </SelectContent>
    </Select>
  )
}
