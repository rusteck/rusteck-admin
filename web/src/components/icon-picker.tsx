import { useT } from '@/i18n'
import { ICONS, MenuIcon } from '@/lib/icons'
import { cn } from '@/lib/utils'

/** A grid of the registered menu icons; `allowNone` adds an empty choice. */
export function IconPicker({ value, onChange, allowNone = true }: { value: string; onChange: (v: string) => void; allowNone?: boolean }) {
  const t = useT()
  return (
    <div className="grid max-h-40 grid-cols-8 gap-1 overflow-y-auto rounded-md border p-1.5">
      {[...(allowNone ? [''] : []), ...Object.keys(ICONS)].map((name) => (
        <button
          key={name || 'none'}
          type="button"
          title={name || t.common.none}
          onClick={() => onChange(name)}
          className={cn(
            'flex aspect-square items-center justify-center rounded-md border border-transparent text-muted-foreground transition hover:bg-muted hover:text-foreground',
            value === name && 'border-primary bg-primary/10 text-primary',
          )}
        >
          {name ? <MenuIcon name={name} className="size-4" /> : <span className="text-[10px]">{t.common.none}</span>}
        </button>
      ))}
    </div>
  )
}
