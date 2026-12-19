import { useEffect, useState } from 'react'
import { Outlet, useLocation } from 'react-router'
import { DynamicPage } from '@/components/dynamic-page'
import { SidebarInset, SidebarProvider } from '@/components/ui/sidebar'
import { useIsMobile } from '@/hooks/use-mobile'
import { flattenMenus, isPage, useMyMenus } from '@/lib/queries'
import { type PageAnimation, useSettings } from '@/stores/settings'
import { useTabs } from '@/stores/tabs'
import { useSite } from '@/lib/site'
import { activeRoot, MIX_RAIL_WIDTH, visible } from '@/lib/menus'
import { AppSidebar, MixSidebar } from './app-sidebar'
import { Header } from './header'
import { TabsBar } from './tabs-bar'
import { Watermark } from './watermark'

/** Opens a tab for every page the user visits. */
function useTrackTabs() {
  const { pathname, search } = useLocation()
  const { data: menus } = useMyMenus()
  const open = useTabs((s) => s.open)
  useEffect(() => {
    const menu = flattenMenus(menus ?? []).find((m) => m.path === pathname && isPage(m))
    if (menu) open({ path: menu.path, title: menu.title, search })
  }, [menus, pathname, search, open])
}

/**
 * Paths of open tabs whose menu asks to stay mounted ("keep alive"), the current one included
 * once visited. Kept pages stay in the DOM, hidden, so their state survives switching tabs.
 */
function useKeptPages(pathname: string) {
  const { data: menus } = useMyMenus()
  const tabs = useTabs((s) => s.tabs)
  const [kept, setKept] = useState<string[]>([])
  const keepable = new Set(flattenMenus(menus ?? []).filter((m) => m.keep_alive && isPage(m)).map((m) => m.path))
  const open = new Set(tabs.map((t) => t.path))
  const next = kept.filter((p) => keepable.has(p) && (open.has(p) || p === pathname))
  if (keepable.has(pathname) && !next.includes(pathname)) next.push(pathname)
  // Adjusting state while rendering (React's documented pattern) avoids a render without the page.
  if (next.length !== kept.length || next.some((p, i) => p !== kept[i])) setKept(next)
  return next
}

const ANIMATIONS: Record<PageAnimation, string> = {
  'fade-slide': 'animate-in fade-in-0 slide-in-from-bottom-1 duration-300',
  fade: 'animate-in fade-in-0 duration-300',
  zoom: 'animate-in fade-in-0 zoom-in-[0.98] duration-300',
  none: '',
}

/** The sidebar the layout mode asks for; phones always get the full menu tree in a drawer. */
function ModeSidebar() {
  const mode = useSettings((s) => s.layoutMode)
  const isMobile = useIsMobile()
  const { pathname } = useLocation()
  const { data: menus = [] } = useMyMenus()
  if (isMobile || mode === 'vertical') return <AppSidebar />
  if (mode === 'mix') return <MixSidebar />
  if (mode === 'top-mix') return <AppSidebar root={activeRoot(visible(menus), pathname) ?? null} />
  return null
}

export function AppLayout() {
  const { pathname } = useLocation()
  const { showTabs, showFooter, layoutMode, pageAnimation } = useSettings()
  const site = useSite()
  const refreshKeys = useTabs((s) => s.refreshKeys)
  const refreshKey = refreshKeys[pathname] ?? 0
  const kept = useKeptPages(pathname)
  useTrackTabs()
  const widths = layoutMode === 'mix' ? { '--sidebar-width': '18rem', '--sidebar-width-icon': MIX_RAIL_WIDTH } : undefined

  return (
    <SidebarProvider style={widths as React.CSSProperties}>
      <ModeSidebar />
      <Watermark />
      <SidebarInset className="min-w-0">
        <div className="sticky top-0 z-20 bg-background">
          <Header />
          {showTabs && <TabsBar />}
        </div>
        <main className="flex-1 p-4 md:p-6">
          {kept.map((path) => (
            <div key={`${path}#${refreshKeys[path] ?? 0}`} hidden={path !== pathname}>
              <DynamicPage path={path} />
            </div>
          ))}
          {!kept.includes(pathname) && (
            <div key={`${pathname}#${refreshKey}`} className={ANIMATIONS[pageAnimation] ?? ANIMATIONS['fade-slide']}>
              <Outlet />
            </div>
          )}
        </main>
        {showFooter && (
          <footer className="border-t px-6 py-3 text-center text-xs text-muted-foreground">
            {site.footer || <>rusteck v{__APP_VERSION__} · MIT ·{' '}
            <a className="underline-offset-4 hover:underline" href="https://github.com/rusteck/rusteck-admin" target="_blank" rel="noreferrer">
              GitHub
            </a></>}
          </footer>
        )}
      </SidebarInset>
    </SidebarProvider>
  )
}
