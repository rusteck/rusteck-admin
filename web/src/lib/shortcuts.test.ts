import { describe, expect, it } from 'vitest'
import { isTyping, matchShortcut, SHORTCUTS, shortcutLabel } from './shortcuts'

const key = (over: Partial<KeyboardEvent>) => ({ key: '', code: '', altKey: false, ctrlKey: false, metaKey: false, ...over })

describe('matchShortcut', () => {
  it('reads Alt shortcuts by key position, whatever character Option typed', () => {
    expect(matchShortcut(key({ altKey: true, code: 'KeyL', key: '¬' }), false)).toBe('lock')
    expect(matchShortcut(key({ altKey: true, code: 'KeyR' }), true)).toBe('refresh')
    expect(matchShortcut(key({ altKey: true, code: 'KeyM' }), false)).toBe('maximize')
    expect(matchShortcut(key({ altKey: true, code: 'KeyT' }), false)).toBe('theme')
    expect(matchShortcut(key({ altKey: true, code: 'KeyX' }), false)).toBeNull()
  })

  it('opens the help with ? unless typing', () => {
    expect(matchShortcut(key({ key: '?' }), false)).toBe('help')
    expect(matchShortcut(key({ key: '?' }), true)).toBeNull()
  })

  it('leaves Ctrl and ⌘ combinations to their own handlers', () => {
    expect(matchShortcut(key({ altKey: true, ctrlKey: true, code: 'KeyL' }), false)).toBeNull()
    expect(matchShortcut(key({ metaKey: true, key: '?' }), false)).toBeNull()
  })
})

describe('shortcutLabel', () => {
  it('uses ⌘ and ⌥ on Apple devices, Ctrl and Alt elsewhere', () => {
    expect(shortcutLabel('search', true)).toBe('⌘K')
    expect(shortcutLabel('search', false)).toBe('Ctrl K')
    expect(shortcutLabel('lock', true)).toBe('⌥L')
    expect(shortcutLabel('lock', false)).toBe('Alt L')
    expect(shortcutLabel('help', false)).toBe('?')
  })

  it('has a label for every shortcut', () => {
    for (const id of SHORTCUTS) expect(shortcutLabel(id, false)).toBeTruthy()
  })
})

describe('isTyping', () => {
  it('is true in text fields only', () => {
    const text = document.createElement('input')
    const box = Object.assign(document.createElement('input'), { type: 'checkbox' })
    const area = document.createElement('textarea')
    expect(isTyping(text)).toBe(true)
    expect(isTyping(area)).toBe(true)
    expect(isTyping(box)).toBe(false)
    expect(isTyping(document.createElement('button'))).toBe(false)
    expect(isTyping(null)).toBe(false)
  })
})
