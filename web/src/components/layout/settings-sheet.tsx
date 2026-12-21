import { useMutation, useQueryClient } from '@tanstack/react-query'
import { Check, Copy, Globe, Import, Monitor, Moon, RotateCcw, Settings2, Sun } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Sheet, SheetContent, SheetDescription, SheetFooter, SheetHeader, SheetTitle, SheetTrigger } from '@/components/ui/sheet'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { Textarea } from '@/components/ui/textarea'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { usePermission } from '@/lib/permission'
import { errorMessage } from '@/lib/queries'
import { type Theme, useTheme } from '@/lib/theme'
import { switchThemeFrom } from '@/lib/theme-transition'
import type { Page } from '@/lib/types'
import { cn } from '@/lib/utils'
import { useSettingsSheet } from '@/stores/layout'
import {
  ACCENTS, type Accent, type ContentWidth, IDLE_LOCK_MINUTES, LAYOUT_MODES, type LayoutMode, MAX_TABS, matchingPreset,
  type PageAnimation, pickSettings, type Preset, PRESETS, presetPatch, presetSettings, RADII, sanitizeSettings, type Settings,
  SITE_DEFAULTS_PARAM, type SidebarVariant, type TabStyle, type UiSize, useSettings,
} from '@/stores/settings'
import { moveTabsStorage } from '@/stores/tabs'

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="grid gap-3">
      <h3 className="text-sm font-medium">{title}</h3>
      {children}
    </section>
  )
}

/** One-of choice as a full-width row of toggles. */
function Choice<T extends string | number>({ value, options, onChange, disabled }: {
  value: T
  options: [T, React.ReactNode][]
  onChange: (v: T) => void
  disabled?: boolean
}) {
  return (
    <ToggleGroup
      variant="outline"
      className="w-full"
      disabled={disabled}
      value={[String(value)]}
      onValueChange={(v) => {
        const hit = options.find(([o]) => String(o) === v[0])
        if (hit) onChange(hit[0])
      }}
    >
      {options.map(([o, label]) => (
        <ToggleGroupItem key={String(o)} value={String(o)} className="flex-1 px-1">
          {label}
        </ToggleGroupItem>
      ))}
    </ToggleGroup>
  )
}

function SwitchRow({ label, hint, checked, onChange, disabled }: {
  label: string
  hint?: string
  checked: boolean
  onChange: (on: boolean) => void
  disabled?: boolean
}) {
  return (
    <Label className="items-start justify-between gap-4 font-normal has-disabled:opacity-50">
      <span className="grid gap-0.5">
        {label}
        {hint && <span className="text-xs text-muted-foreground">{hint}</span>}
      </span>
      <Switch checked={checked} disabled={disabled} onCheckedChange={onChange} />
    </Label>
  )
}

/** Thumbnail of a layout mode: dark blocks are menus, the light area is the page. */
function LayoutThumb({ mode }: { mode: LayoutMode }) {
  const bar = 'rounded-[2px] bg-primary/80'
  const soft = 'rounded-[2px] bg-primary/30'
  return (
    <div className="flex h-12 w-full gap-1 rounded-md bg-muted p-1">
      {mode === 'vertical' && <div className={cn(bar, 'w-1/4')} />}
      {mode === 'mix' && (<><div className={cn(bar, 'w-[12%]')} /><div className={cn(soft, 'w-1/5')} /></>)}
      <div className="flex flex-1 flex-col gap-1">
        <div className={cn('h-2.5', mode === 'horizontal' || mode === 'top-mix' ? bar : 'rounded-[2px] bg-foreground/15')} />
        <div className="flex flex-1 gap-1">
          {mode === 'top-mix' && <div className={cn(soft, 'w-1/4')} />}
          <div className="flex-1 rounded-[2px] bg-background" />
        </div>
      </div>
    </div>
  )
}

/** Thumbnail of a preset: its accent, radius and sidebar shade. */
function PresetThumb({ preset }: { preset: Preset }) {
  const s = presetSettings(preset)
  const color = s.accent === 'neutral' ? 'var(--foreground)' : ACCENTS[s.accent]
  const r = `${s.radius * 0.6}rem`
  return (
    <div className="flex h-12 w-full gap-1 rounded-md bg-muted p-1">
      {s.layoutMode !== 'horizontal' && s.layoutMode !== 'top-mix' && (
        <div className="w-1/4" style={{ borderRadius: r, background: s.sidebarInverted ? 'oklch(0.25 0 0)' : 'var(--background)' }} />
      )}
      <div className="flex flex-1 flex-col gap-1">
        <div className="h-2.5" style={{ borderRadius: r, background: s.layoutMode === 'top-mix' ? color : 'var(--background)' }} />
        <div className="flex flex-1 items-end bg-background p-1" style={{ borderRadius: r }}>
          <div className="h-2 w-1/2" style={{ borderRadius: r, background: color }} />
        </div>
      </div>
    </div>
  )
}

function Tile({ active, onClick, label, children }: { active: boolean; onClick: () => void; label: string; children: React.ReactNode }) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={active}
      className={cn(
        'grid gap-1.5 rounded-lg border p-1.5 text-xs transition outline-none hover:border-primary/50 focus-visible:ring-2 focus-visible:ring-ring/50',
        active && 'border-primary ring-1 ring-primary',
      )}
    >
      {children}
      <span className={cn('truncate', active ? 'font-medium text-foreground' : 'text-muted-foreground')}>{label}</span>
    </button>
  )
}

/** A number setting picked from a short list (0 shown as `zero`, others through `label`). */
function NumberSelect({ value, options, onChange, zero, label, disabled, id }: {
  value: number
  options: readonly number[]
  onChange: (v: number) => void
  zero: string
  label: (n: number) => string
  disabled?: boolean
  id?: string
}) {
  const items = options.map((n) => ({ value: String(n), label: n ? label(n) : zero }))
  // A value set elsewhere (imported, site defaults) that is not in the list still shows.
  if (!options.includes(value)) items.push({ value: String(value), label: label(value) })
  return (
    <Select items={items} value={String(value)} disabled={disabled} onValueChange={(v) => v !== null && onChange(Number(v))}>
      <SelectTrigger id={id} className="w-28 shrink-0"><SelectValue /></SelectTrigger>
      <SelectContent>
        {items.map((i) => <SelectItem key={i.value} value={i.value}>{i.label}</SelectItem>)}
      </SelectContent>
    </Select>
  )
}

/** Label and hint on the left, a control on the right. */
function ControlRow({ label, hint, htmlFor, children }: { label: string; hint?: string; htmlFor?: string; children: React.ReactNode }) {
  return (
    <div className="flex items-start justify-between gap-4">
      <Label htmlFor={htmlFor} className="grid gap-0.5 font-normal">
        {label}
        {hint && <span className="text-xs text-muted-foreground">{hint}</span>}
      </Label>
      {children}
    </div>
  )
}

/** Pastes settings JSON (from "Copy settings") and applies the valid entries. */
function ImportDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const t = useT()
  const s = t.settings
  const [text, setText] = useState('')
  const apply = () => {
    let parsed: unknown
    try {
      parsed = JSON.parse(text)
    } catch {
      parsed = null
    }
    const valid = sanitizeSettings(parsed)
    const n = Object.keys(valid).length
    if (!n) return void toast.error(s.importInvalid)
    useSettings.getState().set(valid)
    if ('persistTabs' in valid) moveTabsStorage()
    toast.success(fmt(s.imported, { n }))
    setText('')
    onOpenChange(false)
  }
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{s.importTitle}</DialogTitle>
          <DialogDescription>{s.importHint}</DialogDescription>
        </DialogHeader>
        <Textarea
          value={text}
          onChange={(e) => setText(e.target.value)}
          rows={10}
          className="font-mono text-xs"
          aria-label={s.importTitle}
          placeholder='{ "accent": "blue", "layoutMode": "top-mix" }'
        />
        <DialogFooter>
          <Button variant="outline" onClick={() => onOpenChange(false)}>{t.common.cancel}</Button>
          <Button onClick={apply} disabled={!text.trim()}>{s.importApply}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

interface ParamRow { id: number; key: string; name: string; description: string | null }

/** Stores `settings` as the site defaults: the public parameter `ui.defaults`, created if missing. */
async function saveSiteDefaults(settings: Settings) {
  const value = JSON.stringify(pickSettings(settings))
  const found = await api.get<Page<ParamRow>>('/params', { keyword: SITE_DEFAULTS_PARAM, page: 1, page_size: 100 })
  const hit = found.list.find((p) => p.key === SITE_DEFAULTS_PARAM)
  const body = {
    key: SITE_DEFAULTS_PARAM,
    name: hit?.name ?? 'Interface defaults',
    value,
    description: hit ? hit.description : 'Default interface settings (JSON) for users who have not changed their own. Set from Interface settings → Save as site defaults.',
    public: true,
  }
  return hit ? api.put(`/params/${hit.id}`, body) : api.post('/params', body)
}

export function SettingsSheet() {
  const t = useT()
  const s = t.settings
  const { theme, setTheme } = useTheme()
  const settings = useSettings()
  const set = (patch: Partial<Settings>) => settings.set(patch)
  const preset = matchingPreset(settings)
  const menuInHeader = settings.layoutMode === 'horizontal'
  const { open, setOpen } = useSettingsSheet()
  const [importing, setImporting] = useState(false)
  const can = usePermission()
  const queryClient = useQueryClient()
  const siteDefaults = useMutation({
    mutationFn: () => saveSiteDefaults(settings),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['site'] })
      toast.success(s.siteDefaultsSaved)
    },
    onError: (e) => toast.error(errorMessage(e)),
  })

  const copy = async () => {
    await navigator.clipboard.writeText(`${JSON.stringify(pickSettings(settings), null, 2)}\n`)
    toast.success(s.copied)
  }

  return (
    <Sheet open={open} onOpenChange={setOpen}>
      <SheetTrigger render={<Button variant="ghost" size="icon" aria-label={t.layout.settings} />}>
        <Settings2 />
      </SheetTrigger>
      <SheetContent className="w-[22rem] gap-0 sm:max-w-[22rem]">
        <SheetHeader>
          <SheetTitle>{s.title}</SheetTitle>
          <SheetDescription>{s.description}</SheetDescription>
        </SheetHeader>
        <Tabs defaultValue="look" className="min-h-0 flex-1 gap-0">
          <TabsList className="mx-4 mb-4 w-[calc(100%-2rem)]">
            <TabsTrigger value="look">{s.tabLook}</TabsTrigger>
            <TabsTrigger value="layout">{s.tabLayout}</TabsTrigger>
            <TabsTrigger value="general">{s.tabGeneral}</TabsTrigger>
          </TabsList>
          <div className="min-h-0 flex-1 overflow-y-auto px-4 pb-4">
            <TabsContent value="look" className="grid gap-6">
              <Section title={s.preset}>
                <div className="grid grid-cols-3 gap-2">
                  {(Object.keys(PRESETS) as Preset[]).map((p) => (
                    <Tile key={p} active={preset === p} label={s.presets[p]} onClick={() => set(presetPatch(p))}>
                      <PresetThumb preset={p} />
                    </Tile>
                  ))}
                </div>
              </Section>
              <Section title={s.theme}>
                <Choice<Theme>
                  value={theme}
                  onChange={(next) => switchThemeFrom(() => setTheme(next))}
                  options={[
                    ['light', <><Sun /> {s.light}</>],
                    ['dark', <><Moon /> {s.dark}</>],
                    ['system', <><Monitor /> {s.system}</>],
                  ]}
                />
              </Section>
              <Section title={s.color}>
                <div className="flex flex-wrap gap-2">
                  {(Object.keys(ACCENTS) as Accent[]).map((accent) => (
                    <button
                      key={accent}
                      type="button"
                      aria-label={s.accents[accent]}
                      title={s.accents[accent]}
                      onClick={() => set({ accent })}
                      className="flex size-8 items-center justify-center rounded-full ring-offset-2 ring-offset-background transition hover:scale-110 data-[active=true]:ring-2 data-[active=true]:ring-foreground/40 dark:data-[accent=neutral]:border"
                      data-active={settings.accent === accent}
                      data-accent={accent}
                      style={{ background: accent === 'neutral' ? 'var(--foreground)' : ACCENTS[accent] }}
                    >
                      {settings.accent === accent && <Check className="size-4 text-background" />}
                    </button>
                  ))}
                </div>
              </Section>
              <Section title={s.radius}>
                <Choice<number> value={settings.radius} onChange={(radius) => set({ radius })} options={RADII.map((r) => [r, `${r * 16}`])} />
              </Section>
              <Section title={s.size}>
                <Choice<UiSize>
                  value={settings.uiSize}
                  onChange={(uiSize) => set({ uiSize })}
                  options={[['compact', s.compact], ['default', s.standard], ['large', s.large]]}
                />
              </Section>
            </TabsContent>

            <TabsContent value="layout" className="grid gap-6">
              <Section title={s.layoutMode}>
                <div className="grid grid-cols-2 gap-2">
                  {LAYOUT_MODES.map((mode) => (
                    <Tile key={mode} active={settings.layoutMode === mode} label={s.modes[mode]} onClick={() => set({ layoutMode: mode })}>
                      <LayoutThumb mode={mode} />
                    </Tile>
                  ))}
                </div>
                <p className="text-xs text-muted-foreground">{s.modeHint}</p>
              </Section>
              <Section title={s.layout}>
                <Choice<SidebarVariant>
                  value={settings.sidebarVariant}
                  disabled={menuInHeader}
                  onChange={(sidebarVariant) => set({ sidebarVariant })}
                  options={[['sidebar', s.sidebar], ['floating', s.floating], ['inset', s.inset]]}
                />
                <SwitchRow label={s.sidebarInverted} checked={settings.sidebarInverted} disabled={menuInHeader} onChange={(sidebarInverted) => set({ sidebarInverted })} />
              </Section>
              <Section title={s.tabs}>
                <SwitchRow label={s.showTabs} checked={settings.showTabs} onChange={(showTabs) => set({ showTabs })} />
                <Choice<TabStyle>
                  value={settings.tabStyle}
                  disabled={!settings.showTabs}
                  onChange={(tabStyle) => set({ tabStyle })}
                  options={[['chrome', s.tabChrome], ['button', s.tabButton]]}
                />
                <ControlRow label={s.maxTabs} hint={s.maxTabsHint} htmlFor="settings-max-tabs">
                  <NumberSelect
                    id="settings-max-tabs"
                    value={settings.maxTabs}
                    options={MAX_TABS}
                    zero={s.unlimited}
                    label={String}
                    disabled={!settings.showTabs}
                    onChange={(maxTabs) => set({ maxTabs })}
                  />
                </ControlRow>
                <SwitchRow
                  label={s.persistTabs}
                  hint={s.persistTabsHint}
                  checked={settings.persistTabs}
                  disabled={!settings.showTabs}
                  onChange={(persistTabs) => {
                    set({ persistTabs })
                    moveTabsStorage()
                  }}
                />
              </Section>
              <Section title={s.contentWidth}>
                <Choice<ContentWidth>
                  value={settings.contentWidth}
                  onChange={(contentWidth) => set({ contentWidth })}
                  options={[['fluid', s.fluid], ['fixed', s.fixed]]}
                />
              </Section>
              <Section title={s.pageAnimation}>
                <Choice<PageAnimation>
                  value={settings.pageAnimation}
                  onChange={(pageAnimation) => set({ pageAnimation })}
                  options={[['fade-slide', s.animations['fade-slide']], ['fade', s.animations.fade], ['zoom', s.animations.zoom], ['none', s.animations.none]]}
                />
              </Section>
              <div className="grid gap-4">
                <SwitchRow label={s.showBreadcrumb} hint={menuInHeader || settings.layoutMode === 'top-mix' ? s.breadcrumbHint : undefined} checked={settings.showBreadcrumb} onChange={(showBreadcrumb) => set({ showBreadcrumb })} />
                <SwitchRow label={s.showFooter} checked={settings.showFooter} onChange={(showFooter) => set({ showFooter })} />
              </div>
            </TabsContent>

            <TabsContent value="general" className="grid gap-6">
              <Section title={s.watermark}>
                <SwitchRow label={s.showWatermark} checked={settings.watermark} onChange={(watermark) => set({ watermark })} />
                <Input
                  value={settings.watermarkText}
                  disabled={!settings.watermark}
                  maxLength={40}
                  placeholder={s.watermarkPlaceholder}
                  aria-label={s.watermarkText}
                  onChange={(e) => set({ watermarkText: e.target.value })}
                />
              </Section>
              <Section title={s.filters}>
                <SwitchRow label={s.grayscale} hint={s.grayscaleHint} checked={settings.grayscale} onChange={(grayscale) => set({ grayscale })} />
                <SwitchRow label={s.colorWeak} hint={s.colorWeakHint} checked={settings.colorWeak} onChange={(colorWeak) => set({ colorWeak })} />
              </Section>
              <Section title={s.lock}>
                <ControlRow label={s.idleLock} hint={s.idleLockHint} htmlFor="settings-idle-lock">
                  <NumberSelect
                    id="settings-idle-lock"
                    value={settings.idleLockMinutes}
                    options={IDLE_LOCK_MINUTES}
                    zero={s.off}
                    label={(n) => fmt(s.minutes, { n })}
                    onChange={(idleLockMinutes) => set({ idleLockMinutes })}
                  />
                </ControlRow>
              </Section>
              {can('system:param:create') && can('system:param:edit') && (
                <Section title={s.siteDefaults}>
                  <p className="text-xs text-muted-foreground">{fmt(s.siteDefaultsHint, { key: SITE_DEFAULTS_PARAM })}</p>
                  <Button variant="outline" disabled={siteDefaults.isPending} onClick={() => siteDefaults.mutate()}>
                    <Globe /> {s.saveSiteDefaults}
                  </Button>
                </Section>
              )}
            </TabsContent>
          </div>
        </Tabs>
        <SheetFooter className="grid grid-cols-2 gap-2 border-t">
          <Button variant="outline" onClick={copy} title={s.copyHint}>
            <Copy /> {s.copy}
          </Button>
          <Button variant="outline" onClick={() => setImporting(true)} title={s.importHint}>
            <Import /> {s.importSettings}
          </Button>
          <Button
            variant="outline"
            className="col-span-2"
            onClick={() => {
              const persisted = settings.persistTabs
              settings.reset()
              if (useSettings.getState().persistTabs !== persisted) moveTabsStorage()
              setTheme('system')
            }}
          >
            <RotateCcw /> {s.reset}
          </Button>
        </SheetFooter>
      </SheetContent>
      <ImportDialog open={importing} onOpenChange={setImporting} />
    </Sheet>
  )
}
