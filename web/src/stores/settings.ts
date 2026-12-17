import { create } from 'zustand'
import { persist } from 'zustand/middleware'

export const ACCENTS = {
  neutral: 'oklch(0.205 0 0)',
  blue: 'oklch(0.546 0.245 262.881)',
  green: 'oklch(0.596 0.145 163.225)',
  violet: 'oklch(0.541 0.281 293.009)',
  orange: 'oklch(0.646 0.222 41.116)',
  rose: 'oklch(0.586 0.253 17.585)',
} as const
export type Accent = keyof typeof ACCENTS
export type SidebarVariant = 'sidebar' | 'floating' | 'inset'
/** Root font size; every rem-based size (text, spacing, controls) follows it. */
export const UI_SIZES = { compact: 15, default: 16, large: 17 } as const
export type UiSize = keyof typeof UI_SIZES

interface Settings {
  accent: Accent
  uiSize: UiSize
  sidebarVariant: SidebarVariant
  showTabs: boolean
  showBreadcrumb: boolean
  showFooter: boolean
}

const DEFAULTS: Settings = {
  accent: 'neutral',
  uiSize: 'default',
  sidebarVariant: 'sidebar',
  showTabs: true,
  showBreadcrumb: true,
  showFooter: true,
}

export const useSettings = create<Settings & { set: (patch: Partial<Settings>) => void; reset: () => void }>()(
  persist(
    (set) => ({ ...DEFAULTS, set: (patch) => set(patch), reset: () => set(DEFAULTS) }),
    { name: 'rusteck-settings' },
  ),
)

// The accent is a `data-accent` attribute on <html>; index.css maps it to theme variables.
function applyAccent() {
  const { accent, uiSize } = useSettings.getState()
  document.documentElement.dataset.accent = accent
  // index.html sets the same size before first paint.
  document.documentElement.style.fontSize = `${UI_SIZES[uiSize] ?? UI_SIZES.default}px`
}
applyAccent()
useSettings.subscribe(applyAccent)
