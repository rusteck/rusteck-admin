import type { ComponentType } from 'react'

/**
 * Lazy loaders for the menu-routable pages, keyed by a menu's `component` value
 * (`system/users` → `src/pages/system/users.tsx`).
 *
 * Tests and fixtures next to the pages are excluded: a glob that matched them would bundle
 * them (with testing-library) into production and let a menu route to them.
 */
const modules = import.meta.glob<{ default: ComponentType }>([
  '../pages/**/*.tsx',
  '!../pages/**/*.test.tsx',
  '!../pages/**/*.spec.tsx',
  '!../pages/**/__tests__/**',
  '!../pages/**/__mocks__/**',
])

const PREFIX = '../pages/'
const SUFFIX = '.tsx'

/** Every routable `component` value. */
export const pageComponents = Object.keys(modules).map((p) => p.slice(PREFIX.length, -SUFFIX.length))

/** The loader for a menu's `component` value, or `undefined` when no such page exists. */
export function pageLoader(component: string) {
  return modules[`${PREFIX}${component}${SUFFIX}`]
}
