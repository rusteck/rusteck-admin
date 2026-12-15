import { useQuery } from '@tanstack/react-query'
import { Building2 } from 'lucide-react'
import { Badge } from '@/components/ui/badge'
import { api } from '@/lib/api'
import { useMe } from '@/lib/queries'
import type { Page } from '@/lib/types'

export interface Tenant {
  id: number
  code: string
  name: string
  enabled: boolean
  expires_at: string | null
  max_users: number | null
  remark: string | null
  users: number
  created_at: string
}

/** Tenants by id, for platform users who may list them; empty otherwise. */
export function useTenants() {
  const { data: me } = useMe()
  const { data } = useQuery({
    queryKey: ['tenants', 'all'],
    queryFn: () => api.get<Page<Tenant>>('/tenants', { page: 1, page_size: 500 }),
    enabled: me?.tenant_id === 0,
    retry: false,
    staleTime: 60_000,
  })
  return data?.list ?? []
}

/** The tenant a row belongs to; nothing for the platform's own rows. */
export function TenantBadge({ id, tenants }: { id: number; tenants: Tenant[] }) {
  if (!id) return null
  const name = tenants.find((t) => t.id === id)?.name ?? `#${id}`
  return <Badge variant="outline" className="gap-1 font-normal"><Building2 className="size-3" />{name}</Badge>
}
