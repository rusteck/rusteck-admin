import { readdirSync, readFileSync, statSync } from 'node:fs'
import path from 'node:path'
import { describe, expect, it } from 'vitest'
import { zhCN } from './zh-CN'

// Menu and button titles are stored in English and translated by looking them up in
// `menus` (see menuTitle). A title the seed adds without an entry there shows in English
// on a Chinese screen, so every title the server seeds must have one.
const SERVER = path.resolve(import.meta.dirname, '../../../server/src')

function rustFiles(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const full = path.join(dir, name)
    return statSync(full).isDirectory() ? rustFiles(full) : name.endsWith('.rs') ? [full] : []
  })
}

/** Titles in `page(parent, title, …)` calls, `(title, "perm:code")` buttons and MENU_GROUPS. */
function seededTitles(source: string): string[] {
  const titles = new Set<string>()
  for (const m of source.matchAll(/\bpage\(\s*"[^"]*",\s*"([^"]+)"/g)) titles.add(m[1])
  for (const m of source.matchAll(/\(\s*"([^"]+)",\s*"[\w-]+(?::[\w-]+){2,}"\s*\)/g)) titles.add(m[1])
  const groups = /const MENU_GROUPS[^=]*=\s*&\[([\s\S]*?)\n\s*\];/.exec(source)?.[1] ?? ''
  for (const m of groups.matchAll(/\(\s*"\/[^"]*",\s*"([^"]+)"/g)) titles.add(m[1])
  for (const m of source.matchAll(/am\.title = Set\("([^"]+)"/g)) titles.add(m[1])
  return [...titles]
}

describe('seeded menu titles', () => {
  const titles = rustFiles(SERVER).flatMap((f) => seededTitles(readFileSync(f, 'utf8')))

  it('are found in the server sources', () => {
    // Guards the parser: if the seed's shape changes, this fails instead of passing on nothing.
    expect(titles).toEqual(expect.arrayContaining(['Dashboard', 'Users', 'Create', 'Organization', 'System Settings', 'Notices']))
  })

  it('all have a Chinese translation', () => {
    expect([...new Set(titles)].filter((t) => !(t in zhCN.menus)).sort()).toEqual([])
  })
})

describe('seededTitles', () => {
  it('reads pages, buttons and groups but not job or dict tuples', () => {
    const src = `
      page("/system", "Users", "/system/users", Some("x"), "Users", 1, &[("Reset password", "system:user:reset-password")]),
      ("Clean logs", "clean_logs", "0 3 * * *", "{}", true),
      ("Gender", "gender", &[("Male", "1", "blue")]),
      const MENU_GROUPS: &[(&str, &str, &str, i32, &[&str])] = &[
          ("/org", "Organization", "Building2", 11, &["/system/users"]),
      ];
    `
    expect(seededTitles(src).sort()).toEqual(['Organization', 'Reset password', 'Users'])
  })
})
