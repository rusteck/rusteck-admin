import { describe, expect, it } from 'vitest'
import { en } from './en'
import { zhCN } from './zh-CN'

type Tree = { [k: string]: string | Tree }

function leaves(t: Tree, prefix = ''): [string, string][] {
  return Object.entries(t).flatMap(([k, v]) => (typeof v === 'string' ? [[prefix + k, v] as [string, string]] : leaves(v, `${prefix}${k}.`)))
}

const placeholders = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort()

// Lookup tables from server text (menu titles, error messages) to the UI language: English can
// leave entries out, since the server already speaks it.
const LOOKUPS = ['menus.', 'serverErrors.', 'systemMessages.']
const fixed = ([k]: [string, string]) => !LOOKUPS.some((p) => k.startsWith(p))

describe('translations', () => {
  const zhAll = leaves(zhCN as unknown as Tree)
  const zh = new Map(zhAll.filter(fixed))
  const all = leaves(en as unknown as Tree).filter(fixed)

  it('have the same keys', () => {
    expect([...zh.keys()].sort()).toEqual(all.map(([k]) => k).sort())
  })

  it('use the same {placeholders}', () => {
    const wrong = all.filter(([k, v]) => placeholders(v).join() !== placeholders(zh.get(k) ?? '').join()).map(([k]) => k)
    expect(wrong).toEqual([])
  })

  it('are never empty', () => {
    expect([...all, ...zhAll].filter(([, v]) => !v.trim()).map(([k]) => k)).toEqual([])
  })
})
