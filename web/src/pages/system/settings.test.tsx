import { screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { fakeApi, renderWithApp } from '@/test/render'
import SettingsPage from './settings'

vi.mock('@/lib/permission', () => ({ usePermission: () => () => true }))

const CONFIG = { captcha_after_failures: 3, max_login_failures: 10, lockout_minutes: 15, single_login: false, session_hours: 24, upload_max_mb: 10 }

let api: ReturnType<typeof fakeApi>
beforeEach(() => {
  api = fakeApi({
    'GET /system/config': CONFIG,
    'PUT /system/config': null,
    'GET /system/mail': { configured: false, host: null, from: null },
  })
  vi.stubGlobal('fetch', api.fetch)
})
afterEach(() => vi.unstubAllGlobals())

describe('SettingsPage', () => {
  it('saves only after a change, and sends the whole config', async () => {
    renderWithApp(<SettingsPage />)
    const save = await screen.findByRole('button', { name: /保存/ })
    expect(save).toHaveProperty('disabled', true)
    const hours = screen.getByLabelText('会话有效期')
    await userEvent.clear(hours)
    await userEvent.type(hours, '12')
    expect(save).toHaveProperty('disabled', false)
    await userEvent.click(save)
    await waitFor(() => expect(api.calls.some((c) => c.method === 'PUT')).toBe(true))
    expect(api.calls.find((c) => c.method === 'PUT')?.body).toEqual({ ...CONFIG, session_hours: 12 })
  })

  it('maps the captcha choice onto the threshold', async () => {
    renderWithApp(<SettingsPage />)
    await userEvent.click(await screen.findByRole('button', { name: '始终需要' }))
    await userEvent.click(screen.getByRole('button', { name: /保存/ }))
    await waitFor(() => expect(api.calls.find((c) => c.method === 'PUT')?.body).toMatchObject({ captcha_after_failures: 0 }))
  })

  it('explains how to turn mail on when it is off', async () => {
    renderWithApp(<SettingsPage />)
    expect(await screen.findByText(/未配置邮件/)).toBeTruthy()
  })
})
