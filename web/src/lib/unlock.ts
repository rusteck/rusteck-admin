import { api } from '@/lib/api'
import { useAuth } from '@/stores/auth'

export interface UnlockRequest {
  username: string
  password: string
  captcha_id?: string
  captcha?: string
}

/**
 * Checks the password on the lock screen by signing in again (`POST /auth/login`, so the server's
 * login limits, captcha and login log apply to unlock attempts too). On success the session goes on
 * with the new token, and the old token is revoked so no second live token is left behind.
 * The page, its tabs and its cached data stay as they are.
 */
export async function unlockSession(req: UnlockRequest): Promise<void> {
  const old = useAuth.getState().token
  const { token } = await api.post<{ token: string }>('/auth/login', req)
  useAuth.getState().setToken(token)
  if (old && old !== token) {
    // Plain fetch: a 401 here (single sign-in already ended it) must not sign the new session out.
    await fetch('/api/auth/logout', {
      method: 'POST',
      headers: { Authorization: `Bearer ${old}`, 'Content-Type': 'application/json' },
      body: '{}',
    }).catch(() => {})
  }
}
