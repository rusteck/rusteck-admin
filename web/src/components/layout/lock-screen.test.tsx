import { screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { Route, Routes } from 'react-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { api } from '@/lib/api'
import { useAuth } from '@/stores/auth'
import { MAX_UNLOCK_FAILURES, useLock } from '@/stores/lock'
import { renderWithApp } from '@/test/render'
import LockScreen from './lock-screen'

type Reply = { status: number; code?: number; msg?: string; data?: unknown }
const ME = { id: 1, username: 'admin', nickname: 'Admin', avatar: null, roles: [], active_role_id: null, permissions: [], is_admin: true }

/** A server whose unlock answers come from `unlocks` in turn; records every call with its token. */
function server(unlocks: Reply[]) {
  const calls: { method: string; url: string; auth: string | null; body: unknown }[] = []
  const fetch = async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input)
    const method = init?.method ?? 'GET'
    const auth = new Headers(init?.headers).get('Authorization')
    calls.push({ method, url, auth, body: typeof init?.body === 'string' ? JSON.parse(init.body) : undefined })
    const json = (r: Reply) =>
      r.status === 204
        ? new Response(null, { status: 204 })
        : new Response(JSON.stringify({ code: r.code ?? (r.status === 200 ? 0 : r.status), msg: r.msg ?? 'x', data: r.data }), { status: r.status })
    if (url === '/api/auth/me') return json({ status: 200, data: ME })
    if (url === '/api/auth/unlock') return json(unlocks.shift() ?? { status: 500 })
    return json({ status: 404 })
  }
  return { fetch, calls }
}

const wrong: Reply = { status: 400, msg: 'wrong password' }

function renderLock() {
  return renderWithApp(
    <Routes>
      <Route path="/login" element={<p>login page</p>} />
      <Route path="*" element={<LockScreen />} />
    </Routes>,
    '/users',
  )
}

async function enter(password: string) {
  const input = await screen.findByLabelText('密码')
  await userEvent.type(input, password)
  await userEvent.click(screen.getByRole('button', { name: '解锁' }))
}

beforeEach(() => {
  useAuth.getState().setToken('old-token')
  useLock.getState().lock()
})

afterEach(() => {
  vi.unstubAllGlobals()
  useAuth.getState().logout()
  useLock.setState({ locked: false, failures: 0 })
})

describe('LockScreen', () => {
  it('unlocks with the right password and keeps the session and its token', async () => {
    const api = server([{ status: 204 }])
    vi.stubGlobal('fetch', api.fetch)
    renderLock()
    expect(await screen.findByText('Admin')).toBeTruthy()
    await enter('secret')
    await waitFor(() => expect(useLock.getState().locked).toBe(false))
    expect(useAuth.getState().token).toBe('old-token')
    const unlock = api.calls.find((c) => c.url === '/api/auth/unlock')
    expect(unlock).toMatchObject({ method: 'POST', auth: 'Bearer old-token', body: { password: 'secret' } })
    // Not a sign-in: no login, no sign-out of the old token.
    expect(api.calls.some((c) => c.url === '/api/auth/login' || c.url === '/api/auth/logout')).toBe(false)
  })

  it('counts wrong passwords and signs out after the last try', async () => {
    vi.stubGlobal('fetch', server(Array.from({ length: MAX_UNLOCK_FAILURES }, () => wrong)).fetch)
    renderLock()
    await enter('nope')
    expect(await screen.findByText(`密码错误，还可以再试 ${MAX_UNLOCK_FAILURES - 1} 次。`)).toBeTruthy()
    for (let i = 1; i < MAX_UNLOCK_FAILURES; i++) await enter('nope')
    expect(await screen.findByText('login page')).toBeTruthy()
    expect(useAuth.getState().token).toBeNull()
    expect(useLock.getState().locked).toBe(false)
  })

  it('keeps the count across a reload', async () => {
    useLock.setState({ failures: MAX_UNLOCK_FAILURES - 1 })
    vi.stubGlobal('fetch', server([wrong]).fetch)
    renderLock()
    await enter('nope')
    expect(await screen.findByText('login page')).toBeTruthy()
  })

  it('signs out when the server refuses more tries', async () => {
    vi.stubGlobal('fetch', server([{ status: 429, msg: 'too many wrong passwords; sign in again' }]).fetch)
    renderLock()
    await enter('secret')
    expect(await screen.findByText('login page')).toBeTruthy()
  })
})

describe('other browser tabs', () => {
  it('follow a lock and take the token another tab signed in with', async () => {
    useLock.setState({ locked: false })
    localStorage.setItem('rusteck-lock', JSON.stringify({ state: { locked: true, failures: 0 }, version: 0 }))
    window.dispatchEvent(new StorageEvent('storage', { key: 'rusteck-lock' }))
    await waitFor(() => expect(useLock.getState().locked).toBe(true))
    localStorage.setItem('rusteck-auth', JSON.stringify({ state: { token: 'from-other-tab' }, version: 0 }))
    window.dispatchEvent(new StorageEvent('storage', { key: 'rusteck-auth' }))
    await waitFor(() => expect(useAuth.getState().token).toBe('from-other-tab'))
  })
})

describe('api 401', () => {
  it('signs out only when the rejected token is still the session token', async () => {
    let release!: () => void
    const gate = new Promise<void>((r) => (release = r))
    vi.stubGlobal('fetch', async () => {
      await gate
      return new Response(JSON.stringify({ code: 401, msg: 'unauthorized' }), { status: 401 })
    })
    const pending = api.get('/users').catch(() => {})
    // The session gets a new token (signed in again in another tab) while the old request is out.
    useAuth.getState().setToken('new-token')
    release()
    await pending
    expect(useAuth.getState().token).toBe('new-token')
  })
})
