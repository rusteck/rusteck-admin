import { create } from 'zustand'
import { persist } from 'zustand/middleware'
import { en, type Messages } from './en'
import { zhCN } from './zh-CN'

export const LOCALES = { 'zh-CN': '简体中文', en: 'English' } as const
export type Locale = keyof typeof LOCALES

const MESSAGES: Record<Locale, Messages> = { 'zh-CN': zhCN, en }

const detect = (): Locale => (navigator.language.toLowerCase().startsWith('zh') ? 'zh-CN' : 'en')

export const useLocale = create<{ locale: Locale; setLocale: (l: Locale) => void }>()(
  persist((set) => ({ locale: detect(), setLocale: (locale) => set({ locale }) }), { name: 'rusteck-locale' }),
)

/** Messages outside React (event handlers, query callbacks). */
export function getT(): Messages {
  return MESSAGES[useLocale.getState().locale]
}

/** Current messages, e.g. `const t = useT(); t.users.title`. */
export function useT(): Messages {
  return MESSAGES[useLocale((s) => s.locale)]
}

/** Fills `{name}` placeholders: `fmt(t.users.edit, { name })`. */
export function fmt(template: string, vars: Record<string, string | number>): string {
  return template.replace(/\{(\w+)\}/g, (_, k: string) => String(vars[k] ?? `{${k}}`))
}

/** Seeded menu titles are English keys; translate them when known, else show as entered. */
export function menuTitle(t: Messages, title: string): string {
  return t.menus[title] ?? title
}

/** Request header so server-side messages could follow the UI language later. */
export function currentLocale(): Locale {
  return useLocale.getState().locale
}
