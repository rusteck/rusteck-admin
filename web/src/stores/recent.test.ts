import { describe, expect, it } from 'vitest'
import { pushRecent, useRecent } from './recent'

describe('pushRecent', () => {
  it('moves a visited page to the front without duplicates, up to the limit', () => {
    expect(pushRecent(['/a', '/b', '/c'], '/c')).toEqual(['/c', '/a', '/b'])
    expect(pushRecent(['/a', '/b'], '/x', 2)).toEqual(['/x', '/a'])
  })
})

describe('useRecent', () => {
  it('records visits and starts over for another user', () => {
    useRecent.setState({ paths: [], owner: undefined })
    useRecent.getState().visit('/a')
    useRecent.getState().visit('/b')
    useRecent.getState().claim(1)
    expect(useRecent.getState().paths).toEqual(['/b', '/a'])
    useRecent.getState().claim(2)
    expect(useRecent.getState().paths).toEqual([])
  })
})
