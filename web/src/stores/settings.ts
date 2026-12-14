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

interface Settings {
  accent: Accent
  sidebarVariant: SidebarVariant
  showTabs: boolean
  showBreadcrumb: boolean
  showFooter: boolean
}

const DEFAULTS: Settings = {
  accent: 'neutral',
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
  document.documentElement.dataset.accent = useSettings.getState().accent
}
applyAccent()
useSettings.subscribe(applyAccent)
