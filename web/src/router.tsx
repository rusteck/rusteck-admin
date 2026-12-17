import { createBrowserRouter, Navigate } from 'react-router'
import { AppLayout } from '@/components/layout/app-layout'
import { DynamicPage, HomeRedirect } from '@/components/dynamic-page'
import { ErrorPage } from '@/components/error-page'
import { LoginPage } from '@/views/login'
import { SetupPage } from '@/views/setup'
import { ForgotPage } from '@/views/forgot'
import { FormFillPage } from '@/views/form-fill'
import { NotificationsPage } from '@/views/notifications'
import { useAuth } from '@/stores/auth'

function RequireAuth({ children }: { children: React.ReactNode }) {
  const token = useAuth((s) => s.token)
  return token ? children : <Navigate to="/login" replace />
}

// Pages are not declared here: the layout resolves the URL against the user's menus
// (from the server) and loads `src/pages/<menu.component>.tsx`.
export const router = createBrowserRouter([
  { path: '/login', element: <LoginPage />, errorElement: <ErrorPage /> },
  { path: '/setup', element: <SetupPage />, errorElement: <ErrorPage /> },
  { path: '/forgot', element: <ForgotPage />, errorElement: <ErrorPage /> },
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
          { path: 'f/:key', element: <FormFillPage /> },
          { path: 'notifications', element: <NotificationsPage /> },
          { path: '*', element: <DynamicPage /> },
        ],
      },
    ],
  },
])
