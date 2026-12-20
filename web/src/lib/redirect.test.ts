import { describe, expect, it } from 'vitest'
import { loginPath, safeRedirect } from './redirect'

const ORIGIN = 'https://admin.example.com'
const safe = (v: string | null) => safeRedirect(v, ORIGIN)

describe('safeRedirect', () => {
  it('keeps paths inside the app, with query and hash', () => {
    expect(safe('/system/users')).toBe('/system/users')
    expect(safe('/system/users?page=2&q=a%20b#top')).toBe('/system/users?page=2&q=a%20b#top')
  })

  it('rejects anything that could leave the site', () => {
    for (const v of [
      'https://evil.example', 'http://admin.example.com.evil.example/', '//evil.example', '///evil.example',
      '/\\evil.example', '\\\\evil.example', 'javascript:alert(1)', 'evil.example', ' /x', '/\t/evil.example',
      'data:text/html,hi',
    ]) {
      expect(safe(v), v).toBeNull()
    }
  })

  it('rejects empty values and the sign-in pages themselves', () => {
    expect(safe(null)).toBeNull()
    expect(safe('')).toBeNull()
    expect(safe('/login?redirect=/x')).toBeNull()
    expect(safe('/setup')).toBeNull()
    expect(safe('/forgot')).toBeNull()
  })
})

describe('loginPath', () => {
  it('carries the current page, encoded', () => {
    expect(loginPath('/system/users?page=2')).toBe('/login?redirect=%2Fsystem%2Fusers%3Fpage%3D2')
  })

  it('leaves out the home page and the sign-in pages', () => {
    expect(loginPath('/')).toBe('/login')
    expect(loginPath('/login')).toBe('/login')
  })
})
