import { beforeEach, describe, expect, it } from 'vitest'
import { moveTab, type PageTab, useTabs } from './tabs'

const tab = (path: string): PageTab => ({ path, title: path.slice(1) })
const paths = (tabs: PageTab[]) => tabs.map((t) => t.path)
const ABCD = ['/a', '/b', '/c', '/d'].map(tab)

describe('moveTab', () => {
  it('moves a tab right, shifting the ones it passes left', () => {
    expect(paths(moveTab(ABCD, '/a', '/c'))).toEqual(['/b', '/c', '/a', '/d'])
  })

  it('moves a tab left, shifting the ones it passes right', () => {
    expect(paths(moveTab(ABCD, '/d', '/b'))).toEqual(['/a', '/d', '/b', '/c'])
  })

  it('moves to either end', () => {
    expect(paths(moveTab(ABCD, '/b', '/d'))).toEqual(['/a', '/c', '/d', '/b'])
    expect(paths(moveTab(ABCD, '/c', '/a'))).toEqual(['/c', '/a', '/b', '/d'])
  })

  it('returns the same array (no store update) for a no-op or unknown path', () => {
    expect(moveTab(ABCD, '/b', '/b')).toBe(ABCD)
    expect(moveTab(ABCD, '/x', '/b')).toBe(ABCD)
    expect(moveTab(ABCD, '/b', '/x')).toBe(ABCD)
  })

  it('does not change its input and keeps each tab (title, search) intact', () => {
    const tabs = [tab('/a'), { path: '/b', title: 'b', search: '?q=1' }]
    const before = structuredClone(tabs)
    expect(moveTab(tabs, '/b', '/a')).toEqual([before[1], before[0]])
    expect(tabs).toEqual(before)
  })
})

describe('useTabs.move', () => {
  beforeEach(() => {
    sessionStorage.clear()
    useTabs.setState({ tabs: ABCD })
  })

  it('reorders the tabs and persists the order for a reload', async () => {
    useTabs.getState().move('/a', '/c')
    expect(paths(useTabs.getState().tabs)).toEqual(['/b', '/c', '/a', '/d'])
    const saved = sessionStorage.getItem('rusteck-tabs') ?? '{}'
    expect(paths(JSON.parse(saved).state.tabs)).toEqual(['/b', '/c', '/a', '/d'])
    // A reload: fresh in-memory state, the saved session read back.
    useTabs.setState({ tabs: [] })
    sessionStorage.setItem('rusteck-tabs', saved)
    await useTabs.persist.rehydrate()
    expect(paths(useTabs.getState().tabs)).toEqual(['/b', '/c', '/a', '/d'])
  })

  it('keeps the moved order when tabs open or close afterwards', () => {
    const { move, open, close } = useTabs.getState()
    move('/d', '/a')
    open(tab('/e'))
    open({ ...tab('/b'), search: '?page=2' })
    expect(paths(useTabs.getState().tabs)).toEqual(['/d', '/a', '/b', '/c', '/e'])
    expect(close(['/a'], '/a')).toBe('/d')
    expect(paths(useTabs.getState().tabs)).toEqual(['/d', '/b', '/c', '/e'])
  })

  it('leaves the state untouched for a no-op move', () => {
    const before = useTabs.getState().tabs
    useTabs.getState().move('/b', '/b')
    expect(useTabs.getState().tabs).toBe(before)
  })
})
