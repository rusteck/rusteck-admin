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
/** fluid: the page fills the width. fixed: at most 1200px, centred (easier reading on wide screens). */
export type ContentWidth = 'fluid' | 'fixed'
/** Choices offered for the idle lock (minutes; 0 is off) and the tab limit (0 is no limit). */
export const IDLE_LOCK_MINUTES = [0, 5, 10, 15, 30, 60] as const
export const MAX_TABS = [0, 5, 10, 15, 20] as const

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
  contentWidth: ContentWidth
  /** Tabs kept in localStorage (new browser tabs and windows see them) instead of this tab's sessionStorage. */
  persistTabs: boolean
  /** Most page tabs open at once; opening one more closes the oldest unpinned one. 0: no limit. */
  maxTabs: number
  /** Lock the screen after this many minutes without input. 0: never. */
  idleLockMinutes: number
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
  contentWidth: 'fluid',
  persistTabs: false,
  maxTabs: 0,
  idleLockMinutes: 0,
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

/** Personal settings a preset leaves alone: watermark, color filters, tab storage and limit, screen lock. */
const OWN: (keyof Settings)[] = ['watermark', 'watermarkText', 'grayscale', 'colorWeak', 'persistTabs', 'maxTabs', 'idleLockMinutes']

/** What picking a preset changes: everything it covers, back to the defaults where it says nothing. */
export const presetPatch = (preset: Preset): Partial<Settings> =>
  Object.fromEntries(Object.entries(presetSettings(preset)).filter(([k]) => !OWN.includes(k as keyof Settings)))

/** The preset the settings match exactly, if any (the personal settings are left out). */
export function matchingPreset(s: Settings): Preset | undefined {
  return (Object.keys(PRESETS) as Preset[]).find((p) => {
    const want = presetSettings(p)
    return (Object.keys(want) as (keyof Settings)[]).every((k) => OWN.includes(k) || want[k] === s[k])
  })
}

export const pickSettings = (s: Settings): Settings =>
  Object.fromEntries((Object.keys(DEFAULTS) as (keyof Settings)[]).map((k) => [k, s[k]])) as unknown as Settings

/** Allowed values of the settings that are one of a few choices; the rest only check their type. */
const CHOICES: Partial<Record<keyof Settings, readonly unknown[]>> = {
  accent: Object.keys(ACCENTS),
  uiSize: Object.keys(UI_SIZES),
  radius: RADII,
  layoutMode: LAYOUT_MODES,
  sidebarVariant: ['sidebar', 'floating', 'inset'],
  tabStyle: ['chrome', 'button'],
  pageAnimation: ['fade-slide', 'fade', 'zoom', 'none'],
  contentWidth: ['fluid', 'fixed'],
}

/**
 * The valid settings in `input` (imported JSON, the site defaults parameter): known keys whose
 * value has the right type and, for choices, an allowed value. Anything else is dropped.
 */
export function sanitizeSettings(input: unknown): Partial<Settings> {
  if (!input || typeof input !== 'object' || Array.isArray(input)) return {}
  const out: Record<string, unknown> = {}
  for (const [k, v] of Object.entries(input)) {
    if (!Object.hasOwn(DEFAULTS, k)) continue
    const key = k as keyof Settings
    const choices = CHOICES[key]
    if (choices ? !choices.includes(v) : typeof v !== typeof DEFAULTS[key]) continue
    if (typeof v === 'number' && !choices && !(Number.isInteger(v) && v >= 0 && v <= 1000)) continue
    if (typeof v === 'string' && v.length > 200) continue
    out[k] = v
  }
  return out as Partial<Settings>
}

/** Public parameter (System → Parameters) holding the site's default settings as JSON. */
export const SITE_DEFAULTS_PARAM = 'ui.defaults'

/** Settings from the site defaults parameter's JSON, or none when it is missing or invalid. */
export function parseSiteDefaults(json: string | undefined): Partial<Settings> {
  if (!json) return {}
  try {
    return sanitizeSettings(JSON.parse(json))
  } catch {
    return {}
  }
}

interface SettingsStore extends Settings {
  set: (patch: Partial<Settings>) => void
  /** Back to the site defaults (or the built-in ones). */
  reset: () => void
  /** Defaults an administrator set for the site (see SITE_DEFAULTS_PARAM); `reset` returns to them. */
  siteDefaults: Partial<Settings>
  /**
   * Takes the site defaults. Settings still equal to the previous defaults (the user changed
   * nothing) switch to the new ones; settings the user chose stay.
   */
  applySiteDefaults: (defaults: Partial<Settings>) => void
}

export const useSettings = create<SettingsStore>()(
  persist(
    (set, get) => ({
      ...DEFAULTS,
      siteDefaults: {},
      set: (patch) => set(patch),
      reset: () => set({ ...DEFAULTS, ...get().siteDefaults }),
      applySiteDefaults: (siteDefaults) => {
        const before = get().siteDefaults
        if (JSON.stringify(before) === JSON.stringify(siteDefaults)) return
        // Still on the previous defaults (nothing chosen here since): follow the new ones.
        const untouched = matchesDefaults(get(), before)
        set(untouched ? { ...DEFAULTS, ...siteDefaults, siteDefaults } : { siteDefaults })
      },
    }),
    { name: 'rusteck-settings', partialize: (s) => ({ ...pickSettings(s), siteDefaults: s.siteDefaults }) },
  ),
)

const matchesDefaults = (s: Settings, site: Partial<Settings>) => {
  const want = { ...DEFAULTS, ...site }
  return (Object.keys(DEFAULTS) as (keyof Settings)[]).every((k) => want[k] === s[k])
}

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
