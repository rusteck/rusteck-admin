import { useQueryClient } from '@tanstack/react-query'
import { useEffect, useRef } from 'react'
import { useLocation, useNavigate } from 'react-router'
import { api } from '@/lib/api'
import { refreshPage } from '@/lib/refresh-page'
import { isTyping, matchShortcut } from '@/lib/shortcuts'
import { useTheme } from '@/lib/theme'
import { centerOf, switchThemeFrom } from '@/lib/theme-transition'
import { useAuth } from '@/stores/auth'
import { useMaximized, useShortcutHelp } from '@/stores/layout'
import { useLock } from '@/stores/lock'
import { clearTabs } from '@/stores/tabs'

/** Signs out: ends the token on the server (best effort), then clears the session here. */
export function useSignOut() {
  const queryClient = useQueryClient()
  const navigate = useNavigate()
  return async () => {
    // Sign out locally even if the server call fails.
    await api.post('/auth/logout').catch(() => {})
    useAuth.getState().logout()
    clearTabs()
    queryClient.clear()
    navigate('/login', { replace: true })
  }
}

/** Actions the header, the command palette and the keyboard shortcuts share. */
export function useAppActions() {
  const queryClient = useQueryClient()
  const { pathname } = useLocation()
  const { resolvedTheme, setTheme } = useTheme()
  const signOut = useSignOut()
  return {
    lock: () => useLock.getState().lock(),
    signOut,
    /** Reloads the current page's data only (as its tab's "Refresh"). */
    refresh: () => void refreshPage(queryClient, pathname),
    toggleMaximize: () => {
      const { maximized, setMaximized } = useMaximized.getState()
      setMaximized(!maximized)
    },
    /** Light ↔ dark, growing from (x, y) when given, else from the last click. */
    toggleTheme: (x?: number, y?: number) => switchThemeFrom(() => setTheme(resolvedTheme === 'dark' ? 'light' : 'dark'), x, y),
    openShortcuts: () => useShortcutHelp.getState().setOpen(true),
  }
}

/** Alt+L lock, Alt+R refresh, Alt+M maximize, Alt+T theme, `?` shortcut help. Off while locked. */
export function useGlobalShortcuts() {
  const actions = useAppActions()
  const ref = useRef(actions)
  useEffect(() => {
    ref.current = actions
  })
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented || useLock.getState().locked) return
      const id = matchShortcut(e, isTyping(e.target))
      if (!id) return
      e.preventDefault()
      const a = ref.current
      if (id === 'lock') a.lock()
      else if (id === 'refresh') a.refresh()
      else if (id === 'maximize') a.toggleMaximize()
      else if (id === 'theme') a.toggleTheme(...centerOf(document.querySelector('[data-theme-toggle]')))
      else if (id === 'help') a.openShortcuts()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])
}
