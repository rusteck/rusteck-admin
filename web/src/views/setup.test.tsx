import { screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { fakeApi, renderWithApp } from '@/test/render'
import { SetupPage } from './setup'

afterEach(() => vi.unstubAllGlobals())

const STATUS = { required: true, database: 'sqlite', version: '0.1.4', token_required: false, database_required: false }

async function toLastStep(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole('button', { name: /下一步/ }))
  await user.click(screen.getByRole('button', { name: /下一步/ }))
  await user.type(screen.getByLabelText('密码'), 'correct horse')
  await user.type(screen.getByLabelText('确认密码'), 'correct horse')
  await user.click(screen.getByRole('button', { name: /下一步/ }))
}

describe('SetupPage', () => {
  it('keeps the demo account only with a new password', async () => {
    const api = fakeApi({ 'GET /setup': STATUS, 'POST /setup': null, 'POST /auth/login': { token: 't', expires_at: 0 } })
    vi.stubGlobal('fetch', api.fetch)
    renderWithApp(<SetupPage />, '/setup')
    const user = userEvent.setup()
    await toLastStep(user)
    expect(screen.queryByLabelText('demo 的新密码')).toBeNull()
    await user.click(screen.getByRole('switch'))
    await user.type(screen.getByLabelText('demo 的新密码'), '1234567')
    await user.click(screen.getByRole('button', { name: /完成初始化/ }))
    expect(api.calls.some((c) => c.method === 'POST')).toBe(false)
    await user.type(screen.getByLabelText('demo 的新密码'), '8')
    await user.click(screen.getByRole('button', { name: /完成初始化/ }))
    await waitFor(() => expect(api.calls.map((c) => `${c.method} ${c.url}`)).toContain('POST /api/setup'))
    const sent = api.calls.find((c) => c.method === 'POST' && c.url === '/api/setup')?.body as Record<string, unknown>
    expect(sent).toMatchObject({ keep_demo: true, demo_password: '12345678', password: 'correct horse' })
    expect(sent).not.toHaveProperty('confirm')
  })

  it('sends no demo password when the demo account goes', async () => {
    const api = fakeApi({ 'GET /setup': STATUS, 'POST /setup': null, 'POST /auth/login': { token: 't', expires_at: 0 } })
    vi.stubGlobal('fetch', api.fetch)
    renderWithApp(<SetupPage />, '/setup')
    const user = userEvent.setup()
    await toLastStep(user)
    await user.click(screen.getByRole('button', { name: /完成初始化/ }))
    await waitFor(() => expect(api.calls.map((c) => `${c.method} ${c.url}`)).toContain('POST /api/setup'))
    expect(api.calls.find((c) => c.method === 'POST' && c.url === '/api/setup')?.body).toMatchObject({ keep_demo: false, demo_password: null })
  })
})
