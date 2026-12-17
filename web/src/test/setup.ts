import { cleanup } from '@testing-library/react'
import { afterEach } from 'vitest'
import { useLocale } from '@/i18n'

// Tests read Chinese strings; the locale would otherwise follow jsdom's navigator.
useLocale.setState({ locale: 'zh-CN' })

afterEach(() => {
  cleanup()
  localStorage.clear()
  useLocale.setState({ locale: 'zh-CN' })
})
