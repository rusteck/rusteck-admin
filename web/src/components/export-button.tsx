import { Download } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { Button } from '@/components/ui/button'
import { useT } from '@/i18n'
import { api } from '@/lib/api'
import { errorMessage } from '@/lib/queries'

type Query = Record<string, string | number | undefined | null>

/** Downloads `path` as a spreadsheet with the page's current filters. */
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
        try {
          await api.download(path, query)
        } catch (e) {
          toast.error(errorMessage(e))
        } finally {
          setBusy(false)
        }
      }}
    >
      <Download className={busy ? 'animate-pulse' : undefined} /> {t.common.export}
    </Button>
  )
}
