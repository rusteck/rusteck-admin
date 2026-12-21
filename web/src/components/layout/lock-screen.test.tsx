import { screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { Route, Routes } from 'react-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { api } from '@/lib/api'
import { unlockSession } from '@/lib/unlock'
import { useAuth } from '@/stores/auth'
import { MAX_UNLOCK_FAILURES, useLock } from '@/stores/lock'
import { renderWithApp } from '@/test/render'
import LockScreen from './lock-screen'

type Reply = { status: number; code?: number; msg?: string; data?: unknown }
const ME = { id: 1, username: 'admin', nickname: 'Admin', avatar: null, roles: [], active_role_id: null, permissions: [], is_admin: true }

/** A server whose login answers come from `logins` in turn; records every call with its token. */
function server(logins: Reply[]) {
  const calls: { method: string; url: string; auth: string | null; body: unknown }[] = []
  const fetch = async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input)
    const method = init?.method ?? 'GET'
    const auth = new Headers(init?.headers).get('Authorization')
    calls.push({ method, url, auth, body: typeof init?.body === 'string' ? JSON.parse(init.body) : undefined })
    const json = (r: Reply) => new Response(JSON.stringify({ code: r.code ?? (r.status === 200 ? 0 : r.status), msg: r.msg ?? 'x', data: r.data }), { status: r.status })
    if (url === '/api/auth/me') return json({ status: 200, data: ME })
    if (url === '/api/auth/login') return json(logins.shift() ?? { status: 500 })
    if (url === '/api/auth/logout') return json({ status: 200 })
    if (url === '/api/auth/captcha') return json({ status: 200, data: { id: 'c1', image: 'data:image/png;base64,' } })
    return json({ status: 404 })
  }
  return { fetch, calls }
}

const wrong: Reply = { status: 400, msg: 'invalid username or password' }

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
  it('unlocks with the right password, keeps the session on a new token and revokes the old one', async () => {
    const api = server([{ status: 200, data: { token: 'new-token', expires_at: 0 } }])
    vi.stubGlobal('fetch', api.fetch)
    renderLock()
    expect(await screen.findByText('Admin')).toBeTruthy()
    await enter('secret')
    await waitFor(() => expect(useLock.getState().locked).toBe(false))
    expect(useAuth.getState().token).toBe('new-token')
    expect(api.calls.find((c) => c.url === '/api/auth/login')?.body).toEqual({ username: 'admin', password: 'secret' })
    await waitFor(() => expect(api.calls.find((c) => c.url === '/api/auth/logout')?.auth).toBe('Bearer old-token'))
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

  it('asks for a captcha when the server wants one', async () => {
    const api = server([{ status: 428, msg: 'captcha required' }, { status: 200, data: { token: 't2', expires_at: 0 } }])
    vi.stubGlobal('fetch', api.fetch)
    renderLock()
    await enter('secret')
    const captcha = await screen.findByLabelText('验证码')
    await userEvent.type(captcha, 'abcd')
    await enter('secret')
    await waitFor(() => expect(useLock.getState().locked).toBe(false))
    expect(api.calls.filter((c) => c.url === '/api/auth/login')[1].body).toMatchObject({ captcha_id: 'c1', captcha: 'abcd' })
  })

  it('signs out when the server has locked the account', async () => {
    vi.stubGlobal('fetch', server([{ status: 429, msg: 'too many failed logins' }]).fetch)
    renderLock()
    await enter('secret')
    expect(await screen.findByText('login page')).toBeTruthy()
  })
})

describe('other browser tabs', () => {
  it('follow a lock and take the token another tab unlocked with', async () => {
    useLock.setState({ locked: false })
    localStorage.setItem('rusteck-lock', JSON.stringify({ state: { locked: true, failures: 0 }, version: 0 }))
    window.dispatchEvent(new StorageEvent('storage', { key: 'rusteck-lock' }))
    await waitFor(() => expect(useLock.getState().locked).toBe(true))
    localStorage.setItem('rusteck-auth', JSON.stringify({ state: { token: 'from-other-tab' }, version: 0 }))
    window.dispatchEvent(new StorageEvent('storage', { key: 'rusteck-auth' }))
    await waitFor(() => expect(useAuth.getState().token).toBe('from-other-tab'))
  })
})

describe('unlockSession', () => {
  it('a 401 from revoking the old token does not end the new session', async () => {
    const fetch = vi.fn(async (input: RequestInfo | URL) =>
      String(input) === '/api/auth/login'
        ? new Response(JSON.stringify({ code: 0, data: { token: 'new-token' } }))
        : new Response(JSON.stringify({ code: 401, msg: 'unauthorized' }), { status: 401 }),
    )
    vi.stubGlobal('fetch', fetch)
    await unlockSession({ username: 'admin', password: 'x' })
    expect(useAuth.getState().token).toBe('new-token')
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
    // The lock screen swaps the token while the old request is still out.
    useAuth.getState().setToken('new-token')
    release()
    await pending
    expect(useAuth.getState().token).toBe('new-token')
  })
})
