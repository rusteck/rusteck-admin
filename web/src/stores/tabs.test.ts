import { beforeEach, describe, expect, it } from 'vitest'
import { useSettings } from './settings'
import { capTabs, clearTabs, moveTab, moveTabsStorage, type PageTab, pinnedFirst, pinTab, useTabs } from './tabs'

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

const pinned = (tabs: PageTab[]) => tabs.filter((t) => t.pinned).map((t) => t.path)

describe('pinTab', () => {
  it('moves a pinned tab to the end of the pinned ones', () => {
    const once = pinTab(ABCD, '/c', true)
    expect(paths(once)).toEqual(['/c', '/a', '/b', '/d'])
    expect(paths(pinTab(once, '/d', true))).toEqual(['/c', '/d', '/a', '/b'])
    expect(pinned(pinTab(once, '/d', true))).toEqual(['/c', '/d'])
  })

  it('moves an unpinned tab to the start of the rest', () => {
    const tabs = pinTab(pinTab(ABCD, '/c', true), '/d', true)
    const next = pinTab(tabs, '/c', false)
    expect(paths(next)).toEqual(['/d', '/c', '/a', '/b'])
    expect(pinned(next)).toEqual(['/d'])
  })

  it('returns the same array when nothing changes', () => {
    expect(pinTab(ABCD, '/a', false)).toBe(ABCD)
    expect(pinTab(ABCD, '/x', true)).toBe(ABCD)
  })
})

describe('moveTab with pinned tabs', () => {
  // /a and /b pinned.
  const tabs = pinTab(pinTab(ABCD, '/a', true), '/b', true)

  it('keeps a dragged tab out of the pinned group', () => {
    expect(paths(moveTab(tabs, '/d', '/a'))).toEqual(['/a', '/b', '/d', '/c'])
    expect(moveTab(tabs, '/c', '/a')).toBe(tabs)
  })

  it('keeps a dragged pinned tab inside the pinned group', () => {
    expect(paths(moveTab(tabs, '/a', '/d'))).toEqual(['/b', '/a', '/c', '/d'])
    expect(paths(moveTab(tabs, '/b', '/a'))).toEqual(['/b', '/a', '/c', '/d'])
  })
})

describe('pinnedFirst', () => {
  it('puts pinned tabs first, keeping the order within each group', () => {
    const tabs = [tab('/a'), { ...tab('/b'), pinned: true }, tab('/c'), { ...tab('/d'), pinned: true }]
    expect(paths(pinnedFirst(tabs))).toEqual(['/b', '/d', '/a', '/c'])
    const sorted = pinnedFirst(tabs)
    expect(pinnedFirst(sorted)).toBe(sorted)
  })
})

describe('useTabs pinning and titles', () => {
  beforeEach(() => {
    sessionStorage.clear()
    useTabs.setState({ tabs: ABCD, titles: {} })
  })

  it('never closes a pinned tab, unless forced', () => {
    const { pin, close } = useTabs.getState()
    pin('/c', true)
    expect(close(['/a', '/b', '/c', '/d'], '/d')).toBe('/c')
    expect(paths(useTabs.getState().tabs)).toEqual(['/c'])
    expect(close(['/c'], '/c')).toBeNull()
    expect(paths(useTabs.getState().tabs)).toEqual(['/c'])
    // A page that no longer exists goes even when pinned.
    close(['/c'], '/x', true)
    expect(useTabs.getState().tabs).toEqual([])
  })

  it('goes to the nearest remaining tab on the left after closing the active one', () => {
    expect(useTabs.getState().close(['/b', '/c'], '/c')).toBe('/a')
    useTabs.setState({ tabs: ABCD })
    expect(useTabs.getState().close(['/a'], '/a')).toBe('/b')
  })

  it('keeps pinned and the order when the menu reopens a tab with a new query', () => {
    const { pin, open } = useTabs.getState()
    pin('/c', true)
    open({ ...tab('/c'), search: '?page=2' })
    expect(useTabs.getState().tabs[0]).toEqual({ path: '/c', title: 'c', search: '?page=2', pinned: true })
  })

  it('saves pins and page titles for a reload, and puts saved pins first', async () => {
    const { pin, setTitle } = useTabs.getState()
    pin('/b', true)
    setTitle('/d', 'Edit Alice')
    const saved = JSON.parse(sessionStorage.getItem('rusteck-tabs') ?? '{}')
    expect(pinned(saved.state.tabs)).toEqual(['/b'])
    expect(saved.state.titles).toEqual({ '/d': 'Edit Alice' })
    // A session saved out of order (hand-edited, older build) comes back pinned-first.
    saved.state.tabs = [tab('/a'), { ...tab('/b'), pinned: true }]
    useTabs.setState({ tabs: [], titles: {} })
    sessionStorage.setItem('rusteck-tabs', JSON.stringify(saved))
    await useTabs.persist.rehydrate()
    expect(paths(useTabs.getState().tabs)).toEqual(['/b', '/a'])
    expect(useTabs.getState().titles).toEqual({ '/d': 'Edit Alice' })
  })

  it('drops a page title when its tab closes or the page clears it', () => {
    const { setTitle, close } = useTabs.getState()
    setTitle('/a', 'A1')
    setTitle('/b', 'B1')
    setTitle('/b', undefined)
    expect(useTabs.getState().titles).toEqual({ '/a': 'A1' })
    close(['/a'], '/d')
    expect(useTabs.getState().titles).toEqual({})
  })

  it('clearTabs empties tabs and titles', () => {
    useTabs.getState().setTitle('/a', 'A1')
    clearTabs()
    expect(useTabs.getState()).toMatchObject({ tabs: [], titles: {} })
  })
})

describe('capTabs', () => {
  it('closes the leftmost unpinned tabs beyond the limit, never the one just opened', () => {
    const tabs = [{ ...tab('/a'), pinned: true }, tab('/b'), tab('/c'), tab('/d')]
    expect(paths(capTabs(tabs, 3, '/d'))).toEqual(['/a', '/c', '/d'])
    expect(paths(capTabs(tabs, 2, '/b'))).toEqual(['/a', '/b'])
  })

  it('keeps everything without a limit or within it', () => {
    expect(capTabs(ABCD, 0, '/d')).toBe(ABCD)
    expect(capTabs(ABCD, 4, '/d')).toBe(ABCD)
  })

  it('cannot close pinned tabs, so they may stay above the limit', () => {
    const pinned = ABCD.map((t) => ({ ...t, pinned: true }))
    expect(paths(capTabs([...pinned, tab('/e')], 2, '/e'))).toEqual(['/a', '/b', '/c', '/d', '/e'])
  })
})

describe('tab limit and owner', () => {
  beforeEach(() => {
    clearTabs()
    useTabs.setState({ owner: undefined })
    useSettings.getState().set({ maxTabs: 0, persistTabs: false })
  })

  it('opening past maxTabs closes the oldest unpinned tab and its custom title', () => {
    useSettings.getState().set({ maxTabs: 2 })
    const { open, setTitle } = useTabs.getState()
    open(tab('/a'))
    setTitle('/a', 'Edit A')
    open(tab('/b'))
    open(tab('/c'))
    expect(paths(useTabs.getState().tabs)).toEqual(['/b', '/c'])
    expect(useTabs.getState().titles).toEqual({})
  })

  it('keeps the tabs of the same user and empties them for another one', () => {
    useTabs.getState().open(tab('/a'))
    useTabs.getState().claim(1)
    expect(paths(useTabs.getState().tabs)).toEqual(['/a'])
    useTabs.getState().claim(1)
    expect(paths(useTabs.getState().tabs)).toEqual(['/a'])
    useTabs.getState().claim(2)
    expect(useTabs.getState().tabs).toEqual([])
  })

  it('saves to localStorage only with persistTabs', () => {
    useTabs.getState().open(tab('/a'))
    expect(sessionStorage.getItem('rusteck-tabs')).toContain('/a')
    expect(localStorage.getItem('rusteck-tabs')).toBeNull()
    useSettings.getState().set({ persistTabs: true })
    moveTabsStorage()
    expect(localStorage.getItem('rusteck-tabs')).toContain('/a')
    expect(sessionStorage.getItem('rusteck-tabs')).toBeNull()
    useSettings.getState().set({ persistTabs: false })
    moveTabsStorage()
    expect(localStorage.getItem('rusteck-tabs')).toBeNull()
    expect(sessionStorage.getItem('rusteck-tabs')).toContain('/a')
  })
})
