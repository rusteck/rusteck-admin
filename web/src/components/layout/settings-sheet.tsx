import { Check, Monitor, Moon, Settings2, Sun } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Label } from '@/components/ui/label'
import { Separator } from '@/components/ui/separator'
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle, SheetTrigger } from '@/components/ui/sheet'
import { Switch } from '@/components/ui/switch'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { useT } from '@/i18n'
import { type Theme, useTheme } from '@/lib/theme'
import { ACCENTS, type Accent, type SidebarVariant, type UiSize, useSettings } from '@/stores/settings'

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="grid gap-3">
      <h3 className="text-sm font-medium">{title}</h3>
      {children}
    </section>
  )
}

export function SettingsSheet() {
  const t = useT()
  const { theme, setTheme } = useTheme()
  const settings = useSettings()
  const themes: [Theme, string, typeof Sun][] = [
    ['light', t.settings.light, Sun],
    ['dark', t.settings.dark, Moon],
    ['system', t.settings.system, Monitor],
  ]
  const variants: [SidebarVariant, string][] = [
    ['sidebar', t.settings.sidebar],
    ['floating', t.settings.floating],
    ['inset', t.settings.inset],
  ]
  const sizes: [UiSize, string][] = [
    ['compact', t.settings.compact],
    ['default', t.settings.standard],
    ['large', t.settings.large],
  ]
  const toggles = [
    ['showTabs', t.settings.showTabs],
    ['showBreadcrumb', t.settings.showBreadcrumb],
    ['showFooter', t.settings.showFooter],
  ] as const

  return (
    <Sheet>
      <SheetTrigger render={<Button variant="ghost" size="icon" aria-label={t.layout.settings} />}>
        <Settings2 />
      </SheetTrigger>
      <SheetContent className="w-80 gap-0 sm:max-w-80">
        <SheetHeader>
          <SheetTitle>{t.settings.title}</SheetTitle>
          <SheetDescription>{t.settings.description}</SheetDescription>
        </SheetHeader>
        <div className="grid gap-6 overflow-y-auto px-4 pb-4">
          <Section title={t.settings.theme}>
            <ToggleGroup
              variant="outline"
              className="w-full"
              value={[theme]}
              onValueChange={(v) => v[0] && setTheme(v[0] as Theme)}
            >
              {themes.map(([value, label, Icon]) => (
                <ToggleGroupItem key={value} value={value} className="flex-1">
                  <Icon /> {label}
                </ToggleGroupItem>
              ))}
            </ToggleGroup>
          </Section>
          <Section title={t.settings.color}>
            <div className="flex flex-wrap gap-2">
              {(Object.keys(ACCENTS) as Accent[]).map((accent) => (
                <button
                  key={accent}
                  type="button"
                  aria-label={accent}
                  title={accent}
                  onClick={() => settings.set({ accent })}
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
          <Section title={t.settings.size}>
            <ToggleGroup
              variant="outline"
              className="w-full"
              value={[settings.uiSize]}
              onValueChange={(v) => v[0] && settings.set({ uiSize: v[0] as UiSize })}
            >
              {sizes.map(([value, label]) => (
                <ToggleGroupItem key={value} value={value} className="flex-1">
                  {label}
                </ToggleGroupItem>
              ))}
            </ToggleGroup>
          </Section>
          <Section title={t.settings.layout}>
            <ToggleGroup
              variant="outline"
              className="w-full"
              value={[settings.sidebarVariant]}
              onValueChange={(v) => v[0] && settings.set({ sidebarVariant: v[0] as SidebarVariant })}
            >
              {variants.map(([value, label]) => (
                <ToggleGroupItem key={value} value={value} className="flex-1">
                  {label}
                </ToggleGroupItem>
              ))}
            </ToggleGroup>
          </Section>
          <Separator />
          <div className="grid gap-4">
            {toggles.map(([key, label]) => (
              <Label key={key} className="justify-between font-normal">
                {label}
                <Switch checked={settings[key]} onCheckedChange={(on) => settings.set({ [key]: on })} />
              </Label>
            ))}
          </div>
          <Separator />
          <Button variant="outline" onClick={() => { settings.reset(); setTheme('system') }}>
            {t.settings.reset}
          </Button>
        </div>
      </SheetContent>
    </Sheet>
  )
}
