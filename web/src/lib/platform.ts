/** Apple keyboards show ⌘ where others use Ctrl. */
export function isApple(nav: Pick<Navigator, 'platform' | 'userAgent'> & { userAgentData?: { platform?: string } } = navigator): boolean {
  const platform = nav.userAgentData?.platform || nav.platform || nav.userAgent
  return /mac|iphone|ipad|ipod/i.test(platform)
}

/** Label of a Ctrl/⌘ shortcut for this platform: `⌘K` on Apple devices, `Ctrl K` elsewhere. */
export function modKey(key: string, apple = isApple()): string {
  return apple ? `⌘${key}` : `Ctrl ${key}`
}

/** Label of an Alt shortcut for this platform: `⌥L` on Apple devices, `Alt L` elsewhere. */
export function altKey(key: string, apple = isApple()): string {
  return apple ? `⌥${key}` : `Alt ${key}`
}
