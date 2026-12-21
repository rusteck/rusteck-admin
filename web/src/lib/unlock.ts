import { api } from '@/lib/api'

/**
 * Checks the password on the lock screen with `POST /auth/unlock`. It is not a sign-in: the
 * session keeps its token, nothing is added to the login log, the username's login limits and
 * captcha are left alone, and under single sign-in other sessions live on. The server limits
 * wrong passwords per user on its own (429). The page, its tabs and its cached data stay as they are.
 */
export async function unlockSession(password: string): Promise<void> {
  await api.post<void>('/auth/unlock', { password })
}
