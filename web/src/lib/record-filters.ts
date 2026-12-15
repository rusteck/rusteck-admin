import { useQuery } from '@tanstack/react-query'
import { api } from '@/lib/api'

/** Records of another generated plugin, as `{ value, label }`. */
export function useRelation(source: string) {
  const { data = [] } = useQuery({
    queryKey: ['relation-options', source],
    queryFn: () => api.get<{ value: number; label: string }[]>(source),
    staleTime: 30_000,
  })
  return data
}

/**
 * Filter state as API parameters: empty values dropped, and dates of date-time fields widened to
 * the whole local day as ISO times.
 */
export function filterParams(filters: Record<string, string>, dateTimeFields: string[] = []) {
  const out: Record<string, string> = {}
  for (const [k, v] of Object.entries(filters)) {
    if (!v) continue
    const field = k.replace(/_(from|to)$/, '')
    if (dateTimeFields.includes(field) && field !== k) {
      out[k] = new Date(`${v}T${k.endsWith('_from') ? '00:00:00' : '23:59:59.999'}`).toISOString()
    } else {
      out[k] = v
    }
  }
  return out
}
