import { describe, expect, it } from 'vitest'
import { isApple, modKey } from './platform'

const nav = (platform: string, userAgent = '', uaPlatform?: string) => ({
  platform,
  userAgent,
  ...(uaPlatform === undefined ? {} : { userAgentData: { platform: uaPlatform } }),
})

describe('modKey', () => {
  it('shows ⌘ on macOS and iOS', () => {
    expect(isApple(nav('MacIntel'))).toBe(true)
    expect(isApple(nav('iPhone'))).toBe(true)
    expect(isApple(nav('', '', 'macOS'))).toBe(true)
    expect(modKey('K', true)).toBe('⌘K')
  })

  it('shows Ctrl on Windows and Linux', () => {
    expect(isApple(nav('Win32'))).toBe(false)
    expect(isApple(nav('Linux x86_64'))).toBe(false)
    expect(isApple(nav('MacIntel', '', 'Windows'))).toBe(false)
    expect(modKey('K', false)).toBe('Ctrl K')
  })

  it('falls back to the user agent when the platform is empty', () => {
    expect(isApple(nav('', 'Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)'))).toBe(true)
    expect(isApple(nav('', 'Mozilla/5.0 (X11; Linux x86_64)'))).toBe(false)
  })
})
