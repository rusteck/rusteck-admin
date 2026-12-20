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
/** Corner radius in rem (shadcn's `--radius`); the smaller and larger radii derive from it. */
export const RADII = [0, 0.25, 0.5, 0.75, 1] as const
/**
 * Where the menus go. vertical: the sidebar tree. horizontal: a menu bar in the header, no sidebar.
 * mix: a column of top-level menus beside the pages of the chosen one. top-mix: top-level menus in
 * the header, the chosen one's pages in the sidebar.
 */
export const LAYOUT_MODES = ['vertical', 'horizontal', 'mix', 'top-mix'] as const
export type LayoutMode = (typeof LAYOUT_MODES)[number]
export type TabStyle = 'chrome' | 'button'
export type PageAnimation = 'fade-slide' | 'fade' | 'zoom' | 'none'

export interface Settings {
  accent: Accent
  uiSize: UiSize
  radius: number
  layoutMode: LayoutMode
  sidebarVariant: SidebarVariant
  /** Dark sidebar on a light page. */
  sidebarInverted: boolean
  showTabs: boolean
  tabStyle: TabStyle
  showBreadcrumb: boolean
  showFooter: boolean
  pageAnimation: PageAnimation
  watermark: boolean
  /** Watermark text; empty shows the signed-in user's name. */
  watermarkText: string
  /** Gray page, e.g. for a day of mourning. */
  grayscale: boolean
  /** Inverted colors for color-weak eyes. */
  colorWeak: boolean
}

const DEFAULTS: Settings = {
  accent: 'neutral',
  uiSize: 'default',
  radius: 0.5,
  layoutMode: 'vertical',
  sidebarVariant: 'sidebar',
  sidebarInverted: false,
  showTabs: true,
  tabStyle: 'chrome',
  showBreadcrumb: true,
  showFooter: true,
  pageAnimation: 'fade-slide',
  watermark: false,
  watermarkText: '',
  grayscale: false,
  colorWeak: false,
}

/** Starting points: each is the defaults with a few changes, so picking one resets the rest. */
export const PRESETS = {
  default: {},
  classic: { accent: 'blue', sidebarInverted: true, layoutMode: 'vertical' },
  compact: { uiSize: 'compact', radius: 0.25, tabStyle: 'button', showFooter: false, pageAnimation: 'fade' },
  soft: { accent: 'violet', uiSize: 'large', radius: 0.75, sidebarVariant: 'floating', tabStyle: 'button' },
  topbar: { accent: 'green', layoutMode: 'top-mix', radius: 0.5 },
} satisfies Record<string, Partial<Settings>>
export type Preset = keyof typeof PRESETS

export const presetSettings = (preset: Preset): Settings => ({ ...DEFAULTS, ...PRESETS[preset] })

/** The preset the settings match exactly, if any (watermark and color filters are left out). */
export function matchingPreset(s: Settings): Preset | undefined {
  const own: (keyof Settings)[] = ['watermark', 'watermarkText', 'grayscale', 'colorWeak']
  return (Object.keys(PRESETS) as Preset[]).find((p) => {
    const want = presetSettings(p)
    return (Object.keys(want) as (keyof Settings)[]).every((k) => own.includes(k) || want[k] === s[k])
  })
}

export const pickSettings = (s: Settings): Settings =>
  Object.fromEntries((Object.keys(DEFAULTS) as (keyof Settings)[]).map((k) => [k, s[k]])) as unknown as Settings

export const useSettings = create<Settings & { set: (patch: Partial<Settings>) => void; reset: () => void }>()(
  persist(
    (set) => ({ ...DEFAULTS, set: (patch) => set(patch), reset: () => set(DEFAULTS) }),
    { name: 'rusteck-settings' },
  ),
)

// Settings that act on the whole page live on <html>: index.css maps `data-accent` to theme
// variables, and index.html applies the same values before first paint.
function applyRoot() {
  const { accent, uiSize, radius, grayscale, colorWeak } = useSettings.getState()
  const root = document.documentElement
  root.dataset.accent = accent
  root.style.fontSize = `${UI_SIZES[uiSize] ?? UI_SIZES.default}px`
  root.style.setProperty('--radius', `${radius ?? DEFAULTS.radius}rem`)
  root.classList.toggle('grayscale-mode', !!grayscale)
  root.classList.toggle('color-weak-mode', !!colorWeak)
}
applyRoot()
useSettings.subscribe(applyRoot)
