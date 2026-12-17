import { useQuery } from '@tanstack/react-query'
import { useEffect } from 'react'
import { api } from '@/lib/api'

/** Public parameters (System → Parameters, marked public), e.g. `site.name`. */
export function useSite() {
  const { data } = useQuery({ queryKey: ['site'], queryFn: () => api.get<Record<string, string>>('/site'), staleTime: 60_000 })
  const name = data?.['site.name'] || 'rusteck'
  useEffect(() => {
    document.title = `${name} admin`
  }, [name])
  return { name, footer: data?.['site.footer'] || '', params: data ?? {} }
}
