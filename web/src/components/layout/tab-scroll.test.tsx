import { render } from '@testing-library/react'
import { useRef } from 'react'
import { describe, expect, it } from 'vitest'
import { edgeMask, FADE, overflowEdges, revealOffset, useTabScroller } from './tab-scroll'

const rect = (left: number, width: number) => ({ left, right: left + width, width } as DOMRect)

describe('revealOffset', () => {
  // A strip 300px wide at x=100, scrolled 50px.
  const scroller = { scrollLeft: 50, getBoundingClientRect: () => rect(100, 300) }
  const at = (left: number, width = 80) => ({ getBoundingClientRect: () => rect(left, width) })

  it('leaves a visible tab alone', () => {
    expect(revealOffset(scroller, at(200))).toBe(50)
  })

  it('scrolls left to a tab cut off on the left, clear of the fade', () => {
    expect(revealOffset(scroller, at(60))).toBe(50 - (100 + FADE - 60))
  })

  it('scrolls right to a tab cut off on the right, clear of the fade', () => {
    expect(revealOffset(scroller, at(380))).toBe(50 + (460 - (400 - FADE)))
  })
})

describe('overflowEdges and edgeMask', () => {
  it('fade only the edges with tabs behind them', () => {
    expect(overflowEdges({ scrollLeft: 0, scrollWidth: 300, clientWidth: 300 })).toEqual({ left: false, right: false })
    expect(overflowEdges({ scrollLeft: 0, scrollWidth: 600, clientWidth: 300 })).toEqual({ left: false, right: true })
    expect(overflowEdges({ scrollLeft: 300, scrollWidth: 600, clientWidth: 300 })).toEqual({ left: true, right: false })
    expect(edgeMask({ left: false, right: false })).toBeUndefined()
    expect(edgeMask({ left: false, right: true })).toMatch(/^linear-gradient\(to right, #000, .*, transparent\)$/)
    expect(edgeMask({ left: true, right: true })).toMatch(/^linear-gradient\(to right, transparent, .*, transparent\)$/)
  })
})

function Strip({ onEdges }: { onEdges: (e: { left: boolean; right: boolean }) => void }) {
  const ref = useRef<HTMLDivElement>(null)
  onEdges(useTabScroller(ref, '/a', 3))
  return <div ref={ref} data-testid="strip" />
}

describe('useTabScroller', () => {
  const setup = (scrollWidth: number) => {
    let edges = { left: false, right: false }
    const { getByTestId } = render(<Strip onEdges={(e) => (edges = e)} />)
    const el = getByTestId('strip')
    Object.defineProperty(el, 'scrollWidth', { value: scrollWidth, configurable: true })
    Object.defineProperty(el, 'clientWidth', { value: 300, configurable: true })
    return { el, edges: () => edges }
  }

  it('turns a vertical wheel into horizontal scrolling when the tabs overflow', () => {
    const { el } = setup(900)
    const wheel = new WheelEvent('wheel', { deltaY: 120, cancelable: true })
    el.dispatchEvent(wheel)
    expect(el.scrollLeft).toBe(120)
    expect(wheel.defaultPrevented).toBe(true)
  })

  it('leaves the wheel alone when nothing overflows, and sideways trackpad scrolls as they are', () => {
    const { el } = setup(300)
    const wheel = new WheelEvent('wheel', { deltaY: 120, cancelable: true })
    el.dispatchEvent(wheel)
    expect(wheel.defaultPrevented).toBe(false)
    Object.defineProperty(el, 'scrollWidth', { value: 900 })
    const sideways = new WheelEvent('wheel', { deltaX: 80, deltaY: 10, cancelable: true })
    el.dispatchEvent(sideways)
    expect(sideways.defaultPrevented).toBe(false)
  })
})
