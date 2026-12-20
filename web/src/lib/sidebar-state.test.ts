import { describe, expect, it } from 'vitest'
import { savedSidebarOpen } from './sidebar-state'

describe('savedSidebarOpen', () => {
  it('restores the state the last toggle saved', () => {
    expect(savedSidebarOpen(true, 'sidebar_state=false')).toBe(false)
    expect(savedSidebarOpen(false, 'a=1; sidebar_state=true; b=2')).toBe(true)
  })

  it('falls back when nothing (or nothing valid) was saved', () => {
    expect(savedSidebarOpen(true, '')).toBe(true)
    expect(savedSidebarOpen(false, 'other_sidebar_state=true')).toBe(false)
    expect(savedSidebarOpen(true, 'sidebar_state=maybe')).toBe(true)
  })
})
