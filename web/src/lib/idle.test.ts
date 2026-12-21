import { renderHook } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { idleFor, useIdle } from './idle'

afterEach(() => vi.useRealTimers())

describe('idleFor', () => {
  it('is never true when off', () => {
    expect(idleFor(0, 10 ** 12, 0)).toBe(false)
  })
  it('counts minutes since the last input', () => {
    expect(idleFor(0, 5 * 60_000 - 1, 5)).toBe(false)
    expect(idleFor(0, 5 * 60_000, 5)).toBe(true)
  })
})

describe('useIdle', () => {
  it('fires after the idle time, and input resets the clock', () => {
    vi.useFakeTimers()
    const onIdle = vi.fn()
    renderHook(() => useIdle(1, onIdle))
    vi.advanceTimersByTime(50_000)
    window.dispatchEvent(new KeyboardEvent('keydown'))
    vi.advanceTimersByTime(40_000)
    expect(onIdle).not.toHaveBeenCalled()
    vi.advanceTimersByTime(30_000)
    expect(onIdle).toHaveBeenCalled()
  })

  it('counts input in other browser tabs (shared through localStorage)', () => {
    vi.useFakeTimers()
    const onIdle = vi.fn()
    renderHook(() => useIdle(1, onIdle))
    vi.advanceTimersByTime(50_000)
    localStorage.setItem('rusteck-last-active', String(Date.now()))
    vi.advanceTimersByTime(40_000)
    expect(onIdle).not.toHaveBeenCalled()
  })

  it('does nothing when off or paused', () => {
    vi.useFakeTimers()
    const onIdle = vi.fn()
    renderHook(() => useIdle(0, onIdle))
    renderHook(() => useIdle(1, onIdle, false))
    vi.advanceTimersByTime(10 * 60_000)
    expect(onIdle).not.toHaveBeenCalled()
  })
})
