import { altKey, isApple, modKey } from '@/lib/platform'

/** App-wide shortcuts, in the order the help dialog lists them. */
export const SHORTCUTS = ['search', 'sidebar', 'lock', 'refresh', 'maximize', 'theme', 'help', 'restore'] as const
export type ShortcutId = (typeof SHORTCUTS)[number]

/** Alt+letter shortcuts, by `KeyboardEvent.code` (the key, whatever character Option types on a Mac). */
const ALT: Record<string, ShortcutId> = { KeyL: 'lock', KeyR: 'refresh', KeyM: 'maximize', KeyT: 'theme' }

/** Keys of a shortcut as shown to the user, e.g. `⌥L` on a Mac and `Alt L` elsewhere. */
export function shortcutLabel(id: ShortcutId, apple = isApple()): string {
  switch (id) {
    case 'search':
      return modKey('K', apple)
    case 'sidebar':
      return modKey('B', apple)
    case 'help':
      return '?'
    case 'restore':
      return 'Esc'
    default: {
      const code = Object.keys(ALT).find((c) => ALT[c] === id)!
      return altKey(code.slice(3), apple)
    }
  }
}

type Keys = Pick<KeyboardEvent, 'key' | 'code' | 'altKey' | 'ctrlKey' | 'metaKey'>

/**
 * The Alt or `?` shortcut a key press is, if any (⌘K, ⌘B and Esc have handlers of their own).
 * `?` is a character while typing, so it only counts outside text fields.
 */
export function matchShortcut(e: Keys, typing: boolean): ShortcutId | null {
  if (e.ctrlKey || e.metaKey) return null
  if (e.altKey) return ALT[e.code] ?? null
  return e.key === '?' && !typing ? 'help' : null
}

/** Whether keys typed into `target` are text (an input, text area or editable element). */
export function isTyping(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false
  if (target.isContentEditable) return true
  if (target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement) return true
  return target instanceof HTMLInputElement && !['checkbox', 'radio', 'button', 'submit', 'reset', 'range', 'color'].includes(target.type)
}
