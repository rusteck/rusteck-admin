import { useQuery } from '@tanstack/react-query'
import { api } from '@/lib/api'

export interface SetupStatus {
  required: boolean
  database: string
  version: string
  /** Finishing needs the setup token printed in the server log (or SETUP_TOKEN). */
  token_required: boolean
  /** The server has no database yet: the wizard picks one first. */
  database_required?: boolean
}

/** Whether the first-run wizard is still pending. */
export const useSetupStatus = () =>
  useQuery({ queryKey: ['setup'], queryFn: () => api.get<SetupStatus>('/setup'), staleTime: 60_000 })
