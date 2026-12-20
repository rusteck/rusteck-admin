import { screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { useLocale } from '@/i18n'
import { renderWithApp } from '@/test/render'
import { SettingsSheet } from './settings-sheet'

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
