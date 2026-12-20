import { useEffect, useState, type RefObject } from 'react'

/** Width of the fade at a scrolled edge; a tab revealed next to it clears the fade. */
export const FADE = 24

/** How far to scroll `scroller` so `tab` is fully visible (and clear of the edge fades): a new scrollLeft. */
export function revealOffset(scroller: { scrollLeft: number; getBoundingClientRect(): DOMRect }, tab: { getBoundingClientRect(): DOMRect }): number {
  const s = scroller.getBoundingClientRect()
  const r = tab.getBoundingClientRect()
  if (r.left < s.left + FADE) return scroller.scrollLeft - (s.left + FADE - r.left)
  if (r.right > s.right - FADE) return scroller.scrollLeft + (r.right - (s.right - FADE))
  return scroller.scrollLeft
}

/** Which edges have tabs scrolled out of view behind them. */
export function overflowEdges(el: { scrollLeft: number; scrollWidth: number; clientWidth: number }) {
  return { left: el.scrollLeft > 1, right: el.scrollLeft + el.clientWidth < el.scrollWidth - 1 }
}

/** CSS mask fading the edges that have more tabs behind them. */
export function edgeMask({ left, right }: { left: boolean; right: boolean }): string | undefined {
  if (!left && !right) return undefined
  return `linear-gradient(to right, ${left ? 'transparent' : '#000'}, #000 ${FADE}px, #000 calc(100% - ${FADE}px), ${right ? 'transparent' : '#000'})`
}

/**
 * Horizontal tab strip behaviour: a vertical mouse wheel scrolls it sideways, the edges fade
 * where tabs are cut off, and the active tab (`[aria-selected=true]`) is kept in view when it
 * changes, when tabs come and go, and when the strip is resized (a narrower window).
 */
export function useTabScroller(ref: RefObject<HTMLElement | null>, activeKey: string, count: number) {
  const [edges, setEdges] = useState({ left: false, right: false })
  useEffect(() => {
    const el = ref.current
    if (!el) return
    const update = () => {
      const next = overflowEdges(el)
      setEdges((e) => (e.left === next.left && e.right === next.right ? e : next))
    }
    const reveal = () => {
      const tab = el.querySelector<HTMLElement>('[aria-selected="true"]')
      if (tab) el.scrollLeft = revealOffset(el, tab)
      update()
    }
    const onWheel = (e: WheelEvent) => {
      // Trackpads already scroll sideways (deltaX); only turn a vertical wheel into horizontal.
      if (Math.abs(e.deltaY) <= Math.abs(e.deltaX) || el.scrollWidth <= el.clientWidth) return
      e.preventDefault()
      el.scrollLeft += e.deltaY
    }
    reveal()
    const observer = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(reveal)
    observer?.observe(el)
    el.addEventListener('scroll', update, { passive: true })
    el.addEventListener('wheel', onWheel, { passive: false })
    return () => {
      observer?.disconnect()
      el.removeEventListener('scroll', update)
      el.removeEventListener('wheel', onWheel)
    }
  }, [ref, activeKey, count])
  return edges
}
