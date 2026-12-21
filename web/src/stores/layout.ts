import { useEffect } from 'react'
import { create } from 'zustand'

/**
 * Content maximized: sidebar and header hidden, the page (and its tab bar) fill the window.
 * Not saved: a reload brings the full layout back, as in vben and pure-admin.
 */
export const useMaximized = create<{ maximized: boolean; setMaximized: (maximized: boolean) => void }>()((set) => ({
  maximized: false,
  setMaximized: (maximized) => set({ maximized }),
}))

/** Escape leaves maximized content, unless it is closing a dialog, menu or popover first. */
export function useEscapeRestores() {
  const { maximized, setMaximized } = useMaximized()
  useEffect(() => {
    if (!maximized) return
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || e.defaultPrevented) return
      if (document.querySelector('[role="dialog"], [role="alertdialog"], [role="menu"], [data-slot="popover-content"]')) return
      setMaximized(false)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [maximized, setMaximized])
}

/** The keyboard shortcuts dialog (`?`). */
export const useShortcutHelp = create<{ open: boolean; setOpen: (open: boolean) => void }>()((set) => ({
  open: false,
  setOpen: (open) => set({ open }),
}))

/** The interface settings sheet, so the command palette can open it too. */
export const useSettingsSheet = create<{ open: boolean; setOpen: (open: boolean) => void }>()((set) => ({
  open: false,
  setOpen: (open) => set({ open }),
}))
