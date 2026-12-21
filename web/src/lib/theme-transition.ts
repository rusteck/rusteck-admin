import { flushSync } from 'react-dom'

type StartViewTransition = (update: () => void) => { ready: Promise<void> }

/** Whether the theme change can animate: the browser has view transitions and motion is welcome. */
export function canAnimateTheme(doc: Document = document, win: Window = window): boolean {
  return typeof (doc as Document & { startViewTransition?: unknown }).startViewTransition === 'function'
    && !win.matchMedia('(prefers-reduced-motion: reduce)').matches
}

/** Radius that covers the viewport from (x, y): the distance to its farthest corner. */
export function coverRadius(x: number, y: number, width: number, height: number): number {
  return Math.hypot(Math.max(x, width - x), Math.max(y, height - y))
}

/** Where the pointer last went down: the default origin, e.g. a theme option in the settings. */
let pointer: [number, number] | undefined
if (typeof window !== 'undefined') {
  window.addEventListener('pointerdown', (e) => (pointer = [e.clientX, e.clientY]), { capture: true, passive: true })
}

/**
 * Runs `change` (a light/dark switch) as a circle growing from (x, y) over the page, e.g. from the
 * clicked button; by default from the last click. Without view transitions, or with reduced
 * motion, it just switches.
 */
export function switchThemeFrom(change: () => void, x = pointer?.[0] ?? window.innerWidth / 2, y = pointer?.[1] ?? 0) {
  if (!canAnimateTheme()) {
    change()
    return
  }
  const root = document.documentElement
  root.dataset.themeTransition = ''
  const start = (document as Document & { startViewTransition: StartViewTransition }).startViewTransition.bind(document)
  const transition = start(() => flushSync(change))
  const r = coverRadius(x, y, window.innerWidth, window.innerHeight)
  transition.ready
    .then(() =>
      root.animate(
        { clipPath: [`circle(0px at ${x}px ${y}px)`, `circle(${r}px at ${x}px ${y}px)`] },
        { duration: 450, easing: 'ease-in-out', pseudoElement: '::view-transition-new(root)' },
      ).finished,
    )
    .catch(() => {})
    .finally(() => delete root.dataset.themeTransition)
}

/** Centre of an element, e.g. the button that switched the theme. */
export function centerOf(el: Element | null | undefined): [number, number] | [] {
  if (!el) return []
  const r = el.getBoundingClientRect()
  return [r.left + r.width / 2, r.top + r.height / 2]
}
