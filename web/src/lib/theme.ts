import { useSyncExternalStore } from 'react'

export type Theme = 'light' | 'dark' | 'system'

const KEY = 'theme'
const media = window.matchMedia('(prefers-color-scheme: dark)')
const listeners = new Set<() => void>()

function stored(): Theme {
  const v = localStorage.getItem(KEY)
  return v === 'light' || v === 'dark' ? v : 'system'
}

function resolve(theme: Theme): 'light' | 'dark' {
  return theme === 'system' ? (media.matches ? 'dark' : 'light') : theme
}

function apply() {
  document.documentElement.classList.toggle('dark', resolve(stored()) === 'dark')
  for (const l of listeners) l()
}

media.addEventListener('change', apply)
apply()

function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

/** Light/dark theme stored in localStorage; `index.html` applies it before first paint. */
export function useTheme() {
  const theme = useSyncExternalStore(subscribe, stored)
  return {
    theme,
    resolvedTheme: resolve(theme),
    setTheme: (next: Theme) => {
      localStorage.setItem(KEY, next)
      apply()
    },
  }
}
