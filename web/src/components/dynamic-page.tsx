import { lazy, Suspense, useMemo, type ComponentType, type LazyExoticComponent } from 'react'
import { Navigate, useLocation } from 'react-router'
import { Skeleton } from '@/components/ui/skeleton'
import { flattenMenus, useMyMenus } from '@/lib/queries'

const modules = import.meta.glob<{ default: ComponentType }>('../pages/**/*.tsx')
const cache = new Map<string, LazyExoticComponent<ComponentType>>()

/** Page component for a menu's `component` value, e.g. `system/users`. */
function pageFor(component: string) {
  const loader = modules[`../pages/${component}.tsx`]
  if (!loader) return null
  let page = cache.get(component)
  if (!page) {
    page = lazy(loader)
    cache.set(component, page)
  }
  return page
}

function Loading() {
  return (
    <div className="space-y-3">
      <Skeleton className="h-8 w-48" />
      <Skeleton className="h-64 w-full" />
    </div>
  )
}

function Message({ title, text }: { title: string; text: string }) {
  return (
    <div className="flex flex-col items-center justify-center gap-2 py-24 text-center">
      <p className="text-4xl font-semibold">{title}</p>
      <p className="text-muted-foreground">{text}</p>
    </div>
  )
}

export function DynamicPage() {
  const { pathname } = useLocation()
  const { data: menus, isLoading } = useMyMenus()
  const menu = useMemo(
    () => flattenMenus(menus ?? []).find((m) => m.path === pathname && m.component),
    [menus, pathname],
  )
  if (isLoading) return <Loading />
  if (!menu?.component) return <Message title="404" text="This page does not exist or you have no access to it." />
  const Page = pageFor(menu.component)
  if (!Page) return <Message title="Missing page" text={`src/pages/${menu.component}.tsx was not found.`} />
  return (
    <Suspense fallback={<Loading />}>
      <Page />
    </Suspense>
  )
}

/** `/` goes to the first page the user can see. */
export function HomeRedirect() {
  const { data: menus, isLoading } = useMyMenus()
  if (isLoading) return <Loading />
  const first = flattenMenus(menus ?? []).find((m) => m.component && !m.hidden)
  return first ? <Navigate to={first.path} replace /> : <Message title="No access" text="Your roles grant no pages." />
}
