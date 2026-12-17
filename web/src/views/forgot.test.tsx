import { screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { fakeApi, renderWithApp } from '@/test/render'
import { ForgotPage } from './forgot'

afterEach(() => vi.unstubAllGlobals())

describe('ForgotPage', () => {
  it('asks for a code, then sets the new password with it', async () => {
    const api = fakeApi({ 'POST /auth/forgot': null, 'POST /auth/reset': null })
    vi.stubGlobal('fetch', api.fetch)
    renderWithApp(<ForgotPage />, '/forgot')
    const user = userEvent.setup()
    await user.type(screen.getByLabelText('邮箱'), 'me@example.com')
    await user.click(screen.getByRole('button', { name: '发送验证码' }))
    await screen.findByText(/me@example.com 绑定了账号/)

    const submit = screen.getByRole('button', { name: '设置新密码' })
    await user.type(screen.getByLabelText('验证码'), '12a34')
    expect(screen.getByLabelText('验证码')).toHaveProperty('value', '1234')
    expect(submit).toHaveProperty('disabled', true)
    await user.type(screen.getByLabelText('验证码'), '56')
    await user.type(screen.getByLabelText('新密码'), 'brand-new-pass')
    await user.type(screen.getByLabelText('确认密码'), 'brand-new-pass')
    await user.click(submit)
    await waitFor(() => expect(api.calls.map((c) => c.url)).toContain('/api/auth/reset'))
    expect(api.calls.at(-1)?.body).toEqual({ email: 'me@example.com', code: '123456', password: 'brand-new-pass' })
  })

  it('does not send mismatched passwords', async () => {
    const api = fakeApi({ 'POST /auth/forgot': null })
    vi.stubGlobal('fetch', api.fetch)
    renderWithApp(<ForgotPage />, '/forgot')
    const user = userEvent.setup()
    await user.type(screen.getByLabelText('邮箱'), 'me@example.com')
    await user.click(screen.getByRole('button', { name: '发送验证码' }))
    await user.type(await screen.findByLabelText('验证码'), '123456')
    await user.type(screen.getByLabelText('新密码'), 'one-password')
    await user.type(screen.getByLabelText('确认密码'), 'another-one')
    await user.click(screen.getByRole('button', { name: '设置新密码' }))
    expect(api.calls.some((c) => c.url === '/api/auth/reset')).toBe(false)
  })
})
