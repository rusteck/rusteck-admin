import { Navigate, useLocation } from 'react-router'
import { loginPath } from '@/lib/redirect'
import { useAuth } from '@/stores/auth'

/** Signed-in pages; anyone else goes to /login. */
export function RequireAuth({ children }: { children: React.ReactNode }) {
  const token = useAuth((s) => s.token)
  const { pathname, search, hash } = useLocation()
  // Signed out (or the session expired, a 401): sign in, then come back here.
  return token ? children : <Navigate to={loginPath(pathname + search + hash)} replace />
}
