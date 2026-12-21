import { useQuery } from '@tanstack/react-query'
import { useEffect } from 'react'
import { api } from '@/lib/api'

/** Public parameters (System → Parameters, marked public), e.g. `site.name`. */
export function useSite() {
  const { data } = useQuery({ queryKey: ['site'], queryFn: () => api.get<Record<string, string>>('/site'), staleTime: 60_000 })
  const name = data?.['site.name'] || 'rusteck'
  return { name, footer: data?.['site.footer'] || '', params: data ?? {}, loaded: data !== undefined }
}

/** Browser tab title: `{page} - {site}`, or `{site} admin` without a page. */
export function documentTitle(page: string | null | undefined, site: string): string {
  return page ? `${page} - ${site}` : `${site} admin`
}

/** Keeps `document.title` on `page` (see documentTitle). One caller per screen. */
export function useDocumentTitle(page?: string | null) {
  const { name } = useSite()
  useEffect(() => {
    document.title = documentTitle(page, name)
  }, [page, name])
}
