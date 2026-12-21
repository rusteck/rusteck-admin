import { create } from 'zustand'
import { persist } from 'zustand/middleware'
import { useAuth } from '@/stores/auth'

/** Wrong passwords on the lock screen before it signs out. */
export const MAX_UNLOCK_FAILURES = 5

const KEY = 'rusteck-lock'
/** Where stores/auth.ts saves the session. */
const AUTH_KEY = 'rusteck-auth'

interface LockState {
  locked: boolean
  /** Wrong passwords since the screen locked; kept across reloads so reloading gains no tries. */
  failures: number
  lock: () => void
  unlock: () => void
  /** Counts a wrong password; returns the tries left. */
  fail: () => number
}

/**
 * Screen lock. Saved in localStorage: a reload, another browser tab or a new window of the same
 * session stay locked until the password is entered. Signing out (or an expired session) ends it.
 */
export const useLock = create<LockState>()(
  persist(
    (set, get) => ({
      locked: false,
      failures: 0,
      lock: () => set({ locked: true }),
      unlock: () => set({ locked: false, failures: 0 }),
      fail: () => {
        const failures = get().failures + 1
        set({ failures })
        return Math.max(MAX_UNLOCK_FAILURES - failures, 0)
      },
    }),
    { name: KEY, partialize: (s) => ({ locked: s.locked, failures: s.failures }) },
  ),
)

// No session, nothing to unlock: the next sign-in starts unlocked.
useAuth.subscribe((s) => {
  if (!s.token && useLock.getState().locked) useLock.getState().unlock()
})

// Locking or unlocking in one browser tab applies to the others. Unlocking also replaces (and
// revokes) the session token, so the other tabs take the new token too, or their next request
// would fail with the old one and sign them out.
if (typeof window !== 'undefined') {
  window.addEventListener('storage', (e) => {
    if (e.key === KEY) void useLock.persist.rehydrate()
    if (e.key === AUTH_KEY) void useAuth.persist.rehydrate()
  })
}
