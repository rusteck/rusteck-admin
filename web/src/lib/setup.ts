import { useQuery } from '@tanstack/react-query'
import { api } from '@/lib/api'

export interface SetupStatus {
  required: boolean
  database: string
  version: string
}

/** Whether the first-run wizard is still pending. */
export const useSetupStatus = () =>
  useQuery({ queryKey: ['setup'], queryFn: () => api.get<SetupStatus>('/setup'), staleTime: 60_000 })
