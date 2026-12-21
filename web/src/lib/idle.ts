import { useEffect } from 'react'

/** Last input in any tab of this site (ms since epoch), so a busy tab keeps idle ones unlocked. */
const KEY = 'rusteck-last-active'
const EVENTS = ['pointerdown', 'pointermove', 'keydown', 'wheel', 'touchstart', 'scroll'] as const
/** At most one localStorage write per this many ms of activity. */
const WRITE_EVERY = 5_000
const CHECK_EVERY = 10_000

function lastActive(): number {
  const n = Number(localStorage.getItem(KEY))
  return Number.isFinite(n) ? n : 0
}

/** Whether `minutes` (0: never) have passed since `last`. */
export function idleFor(last: number, now: number, minutes: number): boolean {
  return minutes > 0 && now - last >= minutes * 60_000
}

/**
 * Calls `onIdle` once nobody has used the site (in any browser tab) for `minutes`; 0 turns it off.
 * `enabled: false` pauses it, e.g. while the screen is already locked.
 */
export function useIdle(minutes: number, onIdle: () => void, enabled = true) {
  useEffect(() => {
    if (!minutes || !enabled) return
    let written = 0
    const touch = () => {
      const now = Date.now()
      if (now - written < WRITE_EVERY) return
      written = now
      localStorage.setItem(KEY, String(now))
    }
    touch()
    for (const e of EVENTS) window.addEventListener(e, touch, { passive: true, capture: true })
    const timer = window.setInterval(() => {
      if (idleFor(lastActive(), Date.now(), minutes)) onIdle()
    }, CHECK_EVERY)
    return () => {
      for (const e of EVENTS) window.removeEventListener(e, touch, { capture: true })
      window.clearInterval(timer)
    }
  }, [minutes, onIdle, enabled])
}
