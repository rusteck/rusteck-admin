import { Minimize2 } from 'lucide-react'
import { lazy, Suspense, useEffect, useState } from 'react'
import { Outlet, useLocation } from 'react-router'
import { DynamicPage } from '@/components/dynamic-page'
import { Button } from '@/components/ui/button'
import { SidebarInset, SidebarProvider } from '@/components/ui/sidebar'
import { useIsMobile } from '@/hooks/use-mobile'
import { flattenMenus, isPage, useMe, useMyMenus } from '@/lib/queries'
import { type PageAnimation, parseSiteDefaults, SITE_DEFAULTS_PARAM, useSettings } from '@/stores/settings'
import { moveTabsStorage, useTabs } from '@/stores/tabs'
import { menuTitle, useT } from '@/i18n'
import { useGlobalShortcuts } from '@/lib/app-actions'
import { useIdle } from '@/lib/idle'
import { useDocumentTitle, useSite } from '@/lib/site'
import { cn } from '@/lib/utils'
import { useVersionCheck } from '@/lib/version-check'
import { useEscapeRestores, useMaximized, useShortcutHelp } from '@/stores/layout'
import { useLock } from '@/stores/lock'
import { useRecent } from '@/stores/recent'
import { activeRoot, MIX_RAIL_WIDTH, visible } from '@/lib/menus'
import { AppSidebar, MixSidebar } from './app-sidebar'
import { Header } from './header'
import { TabsBar } from './tabs-bar'
import { Watermark } from './watermark'

const LockScreen = lazy(() => import('./lock-screen'))
const ShortcutsHelp = lazy(() => import('./shortcuts-help'))

/** Opens a tab for every page the user visits, and lists it under the palette's recent pages. */
function useTrackTabs() {
  const { pathname, search } = useLocation()
  const { data: menus } = useMyMenus()
  const { data: me } = useMe()
  const open = useTabs((s) => s.open)
  const visit = useRecent((s) => s.visit)
  // Tabs and recent pages saved in this browser belong to one user: another one starts empty.
  useEffect(() => {
    if (!me) return
    useTabs.getState().claim(me.id)
    useRecent.getState().claim(me.id)
  }, [me])
  useEffect(() => {
    const menu = flattenMenus(menus ?? []).find((m) => m.path === pathname && isPage(m))
    if (!menu) return
    open({ path: menu.path, title: menu.title, search })
    visit(menu.path)
  }, [menus, pathname, search, open, visit])
}

/** Takes the administrator's site-wide default settings (System → Parameters, `ui.defaults`). */
function useSiteDefaults() {
  const { params, loaded } = useSite()
  const json = params[SITE_DEFAULTS_PARAM]
  useEffect(() => {
    if (!loaded) return
    const persisted = useSettings.getState().persistTabs
    useSettings.getState().applySiteDefaults(parseSiteDefaults(json))
    if (useSettings.getState().persistTabs !== persisted) moveTabsStorage()
  }, [loaded, json])
}

/** Screen lock: the overlay while locked, and the idle timer (Settings → General) that locks it. */
function useScreenLock() {
  const locked = useLock((s) => s.locked)
  const lock = useLock((s) => s.lock)
  const idleMinutes = useSettings((s) => s.idleLockMinutes)
  useIdle(idleMinutes, lock, !locked)
  return locked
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

/** Browser tab title for the current page: its own title (useTabTitle), else its menu's. */
function usePageTitle(pathname: string) {
  const t = useT()
  const { data: menus } = useMyMenus()
  const custom = useTabs((s) => s.titles[pathname])
  const menu = flattenMenus(menus ?? []).find((m) => m.path === pathname && isPage(m))
  useDocumentTitle(custom ?? (menu ? menuTitle(t, menu.title) : undefined))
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
  const { showTabs: tabsOn, showFooter, layoutMode, pageAnimation, contentWidth } = useSettings()
  // Phones have no room for a tab bar: the menu drawer and breadcrumb do the navigation.
  const isMobile = useIsMobile()
  const showTabs = tabsOn && !isMobile
  const site = useSite()
  const refreshKeys = useTabs((s) => s.refreshKeys)
  const refreshKey = refreshKeys[pathname] ?? 0
  const kept = useKeptPages(pathname)
  const t = useT()
  const maximized = useMaximized((s) => s.maximized)
  const setMaximized = useMaximized((s) => s.setMaximized)
  useTrackTabs()
  usePageTitle(pathname)
  useEscapeRestores()
  useGlobalShortcuts()
  useSiteDefaults()
  useVersionCheck()
  const locked = useScreenLock()
  const helpOpen = useShortcutHelp((s) => s.open)
  const [helpUsed, setHelpUsed] = useState(false)
  if (helpOpen && !helpUsed) setHelpUsed(true)
  const widths = layoutMode === 'mix' ? { '--sidebar-width': '18rem', '--sidebar-width-icon': MIX_RAIL_WIDTH } : undefined

  return (
    <>
      {/* Locked: the app stays mounted (pages keep their state) but takes no focus or input. */}
      <SidebarProvider style={widths as React.CSSProperties} inert={locked}>
        {!maximized && <ModeSidebar />}
        <Watermark />
        <SidebarInset className="min-w-0">
          <div className="sticky top-0 z-20 bg-background" data-maximized={maximized || undefined}>
            {!maximized && <Header />}
            {showTabs && <TabsBar />}
          </div>
          {/* Without the tab bar its restore button is gone: offer one over the page. */}
          {maximized && !showTabs && (
            <Button
              variant="outline"
              size="icon-sm"
              className="fixed top-2 right-2 z-30 shadow-sm"
              onClick={() => setMaximized(false)}
              aria-label={t.layout.tabs.restore}
              title={t.layout.tabs.restore}
            >
              <Minimize2 />
            </Button>
          )}
          <main className={cn('flex-1 p-4 md:p-6', contentWidth === 'fixed' && 'mx-auto w-full max-w-[75rem]')}>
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
      {locked && (
        <Suspense fallback={<div className="fixed inset-0 z-[100] bg-background/70 backdrop-blur-2xl" />}>
          <LockScreen />
        </Suspense>
      )}
      {helpUsed && (
        <Suspense fallback={null}>
          <ShortcutsHelp />
        </Suspense>
      )}
    </>
  )
}
