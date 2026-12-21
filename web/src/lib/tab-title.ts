import { createContext, useContext, useEffect } from 'react'
import { useLocation } from 'react-router'
import { useTabs } from '@/stores/tabs'

/** Path of the page being rendered; a kept-alive page is not the one in the URL. */
export const PagePathContext = createContext<string | null>(null)

/**
 * Sets the title of this page's tab and of the browser tab, e.g. `useTabTitle(user && `Edit ${user.name}`)`.
 * An empty value goes back to the menu title. The title stays on the tab until the page sets
 * another one or the tab is closed.
 */
export function useTabTitle(title: string | null | undefined) {
  const { pathname } = useLocation()
  const path = useContext(PagePathContext) ?? pathname
  const setTitle = useTabs((s) => s.setTitle)
  useEffect(() => {
    setTitle(path, title || undefined)
  }, [path, title, setTitle])
}
