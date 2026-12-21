import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Kbd } from '@/components/ui/kbd'
import { useT } from '@/i18n'
import { SHORTCUTS, shortcutLabel } from '@/lib/shortcuts'
import { useShortcutHelp } from '@/stores/layout'

/** `?`: every app-wide shortcut, with this platform's keys (⌘/⌥ on Apple devices, Ctrl/Alt elsewhere). */
export default function ShortcutsHelp() {
  const t = useT()
  const { open, setOpen } = useShortcutHelp()
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{t.layout.shortcuts}</DialogTitle>
          <DialogDescription>{t.layout.shortcutsHint}</DialogDescription>
        </DialogHeader>
        <dl className="grid gap-1">
          {SHORTCUTS.map((id) => (
            <div key={id} className="flex items-center justify-between gap-4 rounded-md px-2 py-1.5 odd:bg-muted/50">
              <dt>{t.layout.shortcutNames[id]}</dt>
              <dd>
                <Kbd>{shortcutLabel(id)}</Kbd>
              </dd>
            </div>
          ))}
        </dl>
      </DialogContent>
    </Dialog>
  )
}
