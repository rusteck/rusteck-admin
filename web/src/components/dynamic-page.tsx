import { lazy, Suspense, useMemo, type ComponentType, type LazyExoticComponent } from 'react'
import { Link, Navigate, useLocation } from 'react-router'
import { Button } from '@/components/ui/button'
import { fmt, menuTitle, useT } from '@/i18n'
import { PageSkeleton } from '@/components/page-skeleton'
import { pageLoader } from '@/lib/pages'
import { PagePathContext } from '@/lib/tab-title'
import { flattenMenus, isPage, menuHref, useMe, useMyMenus } from '@/lib/queries'

const cache = new Map<string, LazyExoticComponent<ComponentType>>()

/** Page component for a menu's `component` value, e.g. `system/users`. */
function pageFor(component: string) {
  const loader = pageLoader(component)
  if (!loader) return null
  let page = cache.get(component)
  if (!page) {
    page = lazy(loader)
    cache.set(component, page)
  }
  return page
}

/** Before the menus arrive the page is unknown; built-in pages live at their component's path. */
function Loading({ path }: { path: string }) {
  return <PageSkeleton component={path.replace(/^\//, '') || 'dashboard'} />
}

function Message({ code, title, text }: { code: string; title: string; text: string }) {
  const t = useT()
  return (
    <div className="flex flex-col items-center justify-center gap-3 py-24 text-center">
      <p className="bg-gradient-to-b from-foreground to-foreground/30 bg-clip-text text-7xl font-bold tracking-tighter text-transparent">{code}</p>
      <p className="text-lg font-semibold">{title}</p>
      <p className="max-w-sm text-muted-foreground">{text}</p>
      <Button className="mt-2" render={<Link to="/" />}>{t.layout.backHome}</Button>
    </div>
  )
}

/** The page for `path` (default: the current URL), resolved against the user's menus. */
export function DynamicPage({ path }: { path?: string }) {
  const t = useT()
  const { pathname: current } = useLocation()
  const pathname = path ?? current
  const { data: menus, isLoading } = useMyMenus()
  const menu = useMemo(
    () => flattenMenus(menus ?? []).find((m) => m.path === pathname && isPage(m)),
    [menus, pathname],
  )
  if (isLoading) return <Loading path={pathname} />
  if (menu?.link && menu.embed) {
    return (
      <iframe
        src={menu.link}
        title={menuTitle(t, menu.title)}
        className="h-[calc(100svh-10rem)] w-full rounded-lg border bg-background"
        referrerPolicy="no-referrer"
      />
    )
  }
  if (!menu?.component) return <Message code="404" title={t.layout.notFound} text={t.layout.notFoundText} />
  const Page = pageFor(menu.component)
  if (!Page) return <Message code="500" title={t.layout.missingPage} text={fmt(t.layout.missingPageText, { file: `src/pages/${menu.component}.tsx` })} />
  return (
    <Suspense fallback={<PageSkeleton component={menu.component} title={menuTitle(t, menu.title)} />}>
      <div className="reveal">
        <PagePathContext value={pathname}>
          <Page />
        </PagePathContext>
      </div>
    </Suspense>
  )
}

/** `/` goes to the first page the user can see. */
export function HomeRedirect() {
  const t = useT()
  const { data: menus, isLoading } = useMyMenus()
  const { data: me, isLoading: meLoading } = useMe()
  if (isLoading || meLoading) return <Loading path="/dashboard" />
  const pages = flattenMenus(menus ?? []).filter(isPage)
  // The active role's home page when the user can open it, else the first page in the sidebar.
  const first = pages.find((m) => m.path === me?.home) ?? pages.find((m) => !m.hidden)
  return first ? <Navigate to={menuHref(first)} replace /> : <Message code="403" title={t.layout.noAccess} text={t.layout.noAccessText} />
}
