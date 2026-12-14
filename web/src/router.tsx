import { createBrowserRouter, Navigate } from 'react-router'
import { AppLayout } from '@/components/app-layout'
import { DynamicPage, HomeRedirect } from '@/components/dynamic-page'
import { LoginPage } from '@/views/login'
import { useAuth } from '@/stores/auth'

function RequireAuth({ children }: { children: React.ReactNode }) {
  const token = useAuth((s) => s.token)
  return token ? children : <Navigate to="/login" replace />
}

// Pages are not declared here: the layout resolves the URL against the user's menus
// (from the server) and loads `src/pages/<menu.component>.tsx`.
export const router = createBrowserRouter([
  { path: '/login', element: <LoginPage /> },
  {
    path: '/',
    element: (
      <RequireAuth>
        <AppLayout />
      </RequireAuth>
    ),
    children: [
      { index: true, element: <HomeRedirect /> },
      { path: '*', element: <DynamicPage /> },
    ],
  },
])
