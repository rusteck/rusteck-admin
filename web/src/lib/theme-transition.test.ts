import { afterEach, describe, expect, it, vi } from 'vitest'
import { canAnimateTheme, coverRadius, switchThemeFrom } from './theme-transition'

const reduced = (matches: boolean) => vi.spyOn(window, 'matchMedia').mockReturnValue({ matches } as MediaQueryList)

afterEach(() => {
  vi.restoreAllMocks()
  delete (document as { startViewTransition?: unknown }).startViewTransition
})

describe('coverRadius', () => {
  it('reaches the farthest corner', () => {
    expect(coverRadius(0, 0, 300, 400)).toBe(500)
    expect(coverRadius(300, 400, 300, 400)).toBe(500)
    expect(coverRadius(150, 0, 300, 400)).toBeCloseTo(Math.hypot(150, 400))
  })
})

describe('switchThemeFrom', () => {
  it('switches at once without view transitions', () => {
    reduced(false)
    const change = vi.fn()
    expect(canAnimateTheme()).toBe(false)
    switchThemeFrom(change, 10, 10)
    expect(change).toHaveBeenCalledOnce()
  })

  it('switches at once when the user prefers reduced motion', () => {
    reduced(true)
    const start = vi.fn()
    Object.assign(document, { startViewTransition: start })
    const change = vi.fn()
    switchThemeFrom(change, 10, 10)
    expect(start).not.toHaveBeenCalled()
    expect(change).toHaveBeenCalledOnce()
  })

  it('runs the change inside a view transition and grows a circle from the given point', async () => {
    reduced(false)
    const animate = vi.fn(() => ({ finished: Promise.resolve() }))
    Object.assign(document.documentElement, { animate })
    Object.assign(document, {
      startViewTransition: (update: () => void) => {
        update()
        return { ready: Promise.resolve() }
      },
    })
    const change = vi.fn()
    switchThemeFrom(change, 20, 30)
    expect(change).toHaveBeenCalledOnce()
    expect(document.documentElement.dataset.themeTransition).toBe('')
    await vi.waitFor(() => expect(animate).toHaveBeenCalled())
    const [keyframes, options] = animate.mock.calls[0] as unknown as [{ clipPath: string[] }, { pseudoElement: string }]
    expect(keyframes.clipPath[0]).toBe('circle(0px at 20px 30px)')
    expect(options.pseudoElement).toBe('::view-transition-new(root)')
    await vi.waitFor(() => expect(document.documentElement.dataset.themeTransition).toBeUndefined())
  })
})
