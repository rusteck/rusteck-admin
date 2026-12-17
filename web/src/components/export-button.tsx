import { Download } from 'lucide-react'
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { useT } from '@/i18n'
import { exportInBackground } from '@/lib/exports'

type Query = Record<string, string | number | undefined | null>

/** Exports `path` as a spreadsheet, in the background, with the page's current filters. */
export function ExportButton({ path, query }: { path: string; query?: Query }) {
  const t = useT()
  const [busy, setBusy] = useState(false)
  return (
    <Button
      variant="outline"
      size="sm"
      disabled={busy}
      onClick={async () => {
        setBusy(true)
        await exportInBackground(path, query)
        setBusy(false)
      }}
    >
      <Download className={busy ? 'animate-pulse' : undefined} /> {t.common.export}
    </Button>
  )
}
