import { type ComponentType, lazy, Suspense } from 'react'
import { createBrowserRouter } from 'react-router'
import { AppLayout } from '@/components/layout/app-layout'
import { DynamicPage, HomeRedirect } from '@/components/dynamic-page'
import { ErrorPage } from '@/components/error-page'
import { PageSkeleton } from '@/components/page-skeleton'
import { RequireAuth } from '@/components/require-auth'

// Screens outside the menus load on demand, like the menu pages (src/lib/pages.ts): someone
// signed in never downloads the setup wizard, and the sign-in page does not carry the app shell.
const LoginPage = lazy(() => import('@/views/login').then((m) => ({ default: m.LoginPage })))
const SetupPage = lazy(() => import('@/views/setup').then((m) => ({ default: m.SetupPage })))
const ForgotPage = lazy(() => import('@/views/forgot').then((m) => ({ default: m.ForgotPage })))
const FormFillPage = lazy(() => import('@/views/form-fill').then((m) => ({ default: m.FormFillPage })))
const NotificationsPage = lazy(() => import('@/views/notifications').then((m) => ({ default: m.NotificationsPage })))

/** A full-screen view: blank while it loads (index.html's boot logo is gone by then, and it is quick). */
const screen = (View: ComponentType) => <Suspense fallback={null}><View /></Suspense>
/** A view inside the layout: a page skeleton while it loads. */
const page = (View: ComponentType, component: string) => (
  <Suspense fallback={<PageSkeleton component={component} />}><View /></Suspense>
)

// Pages are not declared here: the layout resolves the URL against the user's menus
// (from the server) and loads `src/pages/<menu.component>.tsx`.
export const router = createBrowserRouter([
  { path: '/login', element: screen(LoginPage), errorElement: <ErrorPage /> },
  { path: '/setup', element: screen(SetupPage), errorElement: <ErrorPage /> },
  { path: '/forgot', element: screen(ForgotPage), errorElement: <ErrorPage /> },
  {
    path: '/',
    element: (
      <RequireAuth>
        <AppLayout />
      </RequireAuth>
    ),
    errorElement: <ErrorPage />,
    children: [
      {
        // Errors inside a page keep the layout (sidebar, header) on screen.
        errorElement: <ErrorPage />,
        children: [
          { index: true, element: <HomeRedirect /> },
          // Forms from the form designer: any signed-in user may fill one in.
          { path: 'f/:key', element: page(FormFillPage, 'form-fill') },
          { path: 'notifications', element: page(NotificationsPage, 'notifications') },
          { path: '*', element: <DynamicPage /> },
        ],
      },
    ],
  },
])
