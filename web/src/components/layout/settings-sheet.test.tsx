import { screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { useLocale } from '@/i18n'
import { useSettingsSheet } from '@/stores/layout'
import { useSettings } from '@/stores/settings'
import { fakeApi, renderWithApp } from '@/test/render'
import { SettingsSheet } from './settings-sheet'

afterEach(() => {
  // The sheet's open state is app-wide (the command palette opens it too).
  useSettingsSheet.setState({ open: false })
  useSettings.setState({ siteDefaults: {} })
  useSettings.getState().reset()
  vi.unstubAllGlobals()
})

describe('SettingsSheet accent colors', () => {
  it('names each color in the UI language', async () => {
    renderWithApp(<SettingsSheet />)
    await userEvent.click(screen.getByRole('button', { name: '界面设置' }))
    expect(await screen.findByRole('button', { name: '蓝色' })).toHaveProperty('title', '蓝色')
    expect(screen.queryByRole('button', { name: 'blue' })).toBeNull()
  })

  it('follows a switch to English', async () => {
    useLocale.setState({ locale: 'en' })
    renderWithApp(<SettingsSheet />)
    await userEvent.click(screen.getByRole('button', { name: 'Settings' }))
    expect(await screen.findByRole('button', { name: 'Violet' })).toBeTruthy()
  })
})

describe('SettingsSheet presets', () => {
  it('keep the personal settings (screen lock, tab storage)', async () => {
    useSettings.getState().set({ idleLockMinutes: 15, persistTabs: true, accent: 'rose' })
    renderWithApp(<SettingsSheet />)
    await userEvent.click(screen.getByRole('button', { name: '界面设置' }))
    await userEvent.click(await screen.findByRole('button', { name: '经典' }))
    expect(useSettings.getState()).toMatchObject({ accent: 'blue', idleLockMinutes: 15, persistTabs: true })
  })
})

describe('SettingsSheet import', () => {
  it('applies the valid entries of pasted JSON', async () => {
    renderWithApp(<SettingsSheet />)
    await userEvent.click(screen.getByRole('button', { name: '界面设置' }))
    await userEvent.click(await screen.findByRole('button', { name: '导入' }))
    const box = await screen.findByRole('textbox', { name: '导入配置' })
    await userEvent.click(box)
    await userEvent.paste('{"accent":"green","contentWidth":"fixed","layoutMode":"nope"}')
    await userEvent.click(screen.getByRole('button', { name: '应用' }))
    expect(useSettings.getState()).toMatchObject({ accent: 'green', contentWidth: 'fixed', layoutMode: 'vertical' })
  })
})

describe('SettingsSheet site defaults', () => {
  const ADMIN = { id: 1, username: 'admin', roles: [], permissions: [], is_admin: true }

  it('is offered to those who may edit parameters, and updates ui.defaults', async () => {
    const api = fakeApi({
      'GET /auth/me': ADMIN,
      'GET /params': { list: [{ id: 7, key: 'ui.defaults', name: 'UI', description: null }], total: 1, page: 1, page_size: 100 },
      'PUT /params/7': null,
    })
    vi.stubGlobal('fetch', api.fetch)
    useSettings.getState().set({ accent: 'violet' })
    renderWithApp(<SettingsSheet />)
    await userEvent.click(screen.getByRole('button', { name: '界面设置' }))
    await userEvent.click(await screen.findByRole('tab', { name: '通用' }))
    await userEvent.click(await screen.findByRole('button', { name: '设为全站默认' }))
    await waitFor(() => expect(api.calls.some((c) => c.method === 'PUT')).toBe(true))
    const put = api.calls.find((c) => c.method === 'PUT')!.body as { key: string; value: string; public: boolean }
    expect(put.key).toBe('ui.defaults')
    expect(put.public).toBe(true)
    expect(JSON.parse(put.value)).toMatchObject({ accent: 'violet' })
  })

  it('is hidden from everyone else', async () => {
    vi.stubGlobal('fetch', fakeApi({ 'GET /auth/me': { ...ADMIN, is_admin: false } }).fetch)
    renderWithApp(<SettingsSheet />)
    await userEvent.click(screen.getByRole('button', { name: '界面设置' }))
    await userEvent.click(await screen.findByRole('tab', { name: '通用' }))
    expect(await screen.findByText('空闲自动锁屏')).toBeTruthy()
    expect(screen.queryByRole('button', { name: '设为全站默认' })).toBeNull()
  })
})
