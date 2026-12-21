import { Search } from 'lucide-react'
import { lazy, Suspense, useEffect, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Kbd } from '@/components/ui/kbd'
import { useT } from '@/i18n'
import { modKey } from '@/lib/platform'
import { useLock } from '@/stores/lock'

const CommandPalette = lazy(() => import('./command-palette'))
/** Starts loading the palette early (on hover or focus of its button), so it opens at once. */
const preload = () => void import('./command-palette')

/** ⌘K / Ctrl+K: search pages and run actions (the palette itself loads on first use). */
export function CommandSearch() {
  const t = useT()
  const [open, setOpen] = useState(false)
  // Mounted from the first open on, so closing keeps its exit animation.
  const [used, setUsed] = useState(false)
  const show = (next: boolean) => {
    if (next) setUsed(true)
    setOpen(next)
  }

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key.toLowerCase() === 'k' && (e.metaKey || e.ctrlKey) && !useLock.getState().locked) {
        e.preventDefault()
        setUsed(true)
        setOpen((o) => !o)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  return (
    <>
      <Button
        variant="outline"
        size="sm"
        className="hidden w-40 justify-start text-muted-foreground md:flex xl:w-52"
        onClick={() => show(true)}
        onPointerEnter={preload}
        onFocus={preload}
      >
        <Search />
        <span className="flex-1 text-left">{t.layout.searchMenus}</span>
        <Kbd>{modKey('K')}</Kbd>
      </Button>
      <Button variant="ghost" size="icon" className="md:hidden" onClick={() => show(true)} aria-label={t.layout.searchMenus}>
        <Search />
      </Button>
      {used && (
        <Suspense fallback={null}>
          <CommandPalette open={open} onOpenChange={show} />
        </Suspense>
      )}
    </>
  )
}
