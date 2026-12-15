import { screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { useAuth } from '@/stores/auth'
import { fakeApi, renderWithApp } from '@/test/render'
import { LoginPage } from './login'

afterEach(() => {
  vi.unstubAllGlobals()
  useAuth.getState().logout()
})

const server = (options: object, login: unknown = { token: 'new-token', expires_at: 0 }) =>
  fakeApi({
    'GET /auth/options': { captcha_always: false, password_reset: false, demo: false, ...options },
    'GET /setup': { required: false, token_required: false },
    'GET /site': { name: 'rusteck' },
    'POST /auth/login': login,
  })

describe('LoginPage', () => {
  it('offers password reset only when mail is set up', async () => {
    vi.stubGlobal('fetch', server({ password_reset: true }).fetch)
    renderWithApp(<LoginPage />, '/login')
    expect(await screen.findByRole('link', { name: '忘记密码？' })).toHaveProperty('pathname', '/forgot')
  })

  it('hides the demo accounts outside a demo', async () => {
    vi.stubGlobal('fetch', server({}).fetch)
    renderWithApp(<LoginPage />, '/login')
    await screen.findByRole('button', { name: '登录' })
    expect(screen.queryByText(/演示账号/)).toBeNull()
    expect(screen.queryByRole('link', { name: '忘记密码？' })).toBeNull()
  })

  it('fills the demo account on a demo, then signs in', async () => {
    const api = server({ demo: true })
    vi.stubGlobal('fetch', api.fetch)
    renderWithApp(<LoginPage />, '/login')
    await userEvent.click(await screen.findByText(/演示账号/))
    await userEvent.click(screen.getByRole('button', { name: '登录' }))
    await waitFor(() => expect(useAuth.getState().token).toBe('new-token'))
    expect(api.calls.find((c) => c.method === 'POST')?.body).toMatchObject({ username: 'admin', password: '123456' })
  })
})
