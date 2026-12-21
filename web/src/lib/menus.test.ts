import { describe, expect, it } from 'vitest'
import { holdsPath } from './menus'
import type { MenuNode } from './types'

const node = (id: number, path: string, children: MenuNode[] = [], hidden = false): MenuNode => ({
  id, parent_id: 0, title: path, path, component: null, icon: null, sort: id, hidden, permission: null,
  keep_alive: false, link: null, embed: false, query: null, children,
})

describe('holdsPath', () => {
  const org = node(1, '/org', [node(2, '/system/users'), node(3, '/nested', [node(4, '/system/deep')]), node(5, '/system/secret', [], true)])

  it('finds pages below a group whose own path does not prefix them', () => {
    expect(holdsPath(org, '/system/users')).toBe(true)
    expect(holdsPath(org, '/system/users/7')).toBe(true)
  })

  it('looks through nested groups', () => {
    expect(holdsPath(org, '/system/deep')).toBe(true)
  })

  it('ignores hidden menus and other pages', () => {
    expect(holdsPath(org, '/system/secret')).toBe(false)
    expect(holdsPath(org, '/system/users-archive')).toBe(false)
    expect(holdsPath(org, '/org')).toBe(false)
  })
})
