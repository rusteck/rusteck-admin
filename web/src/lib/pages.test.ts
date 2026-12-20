import { describe, expect, it } from 'vitest'
import { pageComponents, pageLoader } from './pages'

describe('page glob', () => {
  it('maps menu components to page files', () => {
    expect(pageComponents).toEqual(expect.arrayContaining(['dashboard', 'profile', 'system/settings', 'system/users', 'plugins/notice/index']))
    expect(pageLoader('system/settings')).toBeTypeOf('function')
  })

  it('leaves out tests, specs and test folders', () => {
    expect(pageComponents.filter((c) => /\.(test|spec)$|(^|\/)__(tests|mocks)__\//.test(c))).toEqual([])
    // A menu pointing at a test file gets the missing-page response, not the test.
    expect(pageLoader('system/settings.test')).toBeUndefined()
  })
})
