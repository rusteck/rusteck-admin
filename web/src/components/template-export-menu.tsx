import { useMutation, useQuery } from '@tanstack/react-query'
import { ChevronDown, Download, FileDown, FileSpreadsheet, FileUp } from 'lucide-react'
import { useRef } from 'react'
import { toast } from 'sonner'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { exportInBackground } from '@/lib/exports'
import { errorMessage } from '@/lib/queries'

interface Available { key: string; name: string; table_name: string; params: string[]; can_import: boolean }

type Query = Record<string, string | number | undefined | null>

/**
 * Export (and import) through the export templates set up for `table`, for business pages.
 * Shows nothing when the caller has no template for it. `query` is the page's current filters;
 * each template reads the parameters its conditions name.
 */
export function TemplateExportMenu({ table, query, onImported }: { table: string; query?: Query; onImported?: () => void }) {
  const t = useT()
  const s = t.exportTemplates
  const file = useRef<HTMLInputElement>(null)
  const importing = useRef<Available | null>(null)
  const { data = [] } = useQuery({
    queryKey: ['export-templates', 'available', table],
    queryFn: () => api.get<Available[]>('/export-templates/available', { table }),
    staleTime: 60_000,
  })
  const upload = useMutation({
    mutationFn: ({ key, f }: { key: string; f: File }) => api.upload<{ imported: number }>(`/export-templates/${key}/import`, [f]),
    onSuccess: (r) => {
      toast.success(fmt(s.imported, { count: r.imported }))
      onImported?.()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  if (!data.length) return null
  const run = async (tpl: Available, what: 'export' | 'sample') => {
    if (what === 'export') return exportInBackground(`/export-templates/${tpl.key}/export`, Object.fromEntries(tpl.params.map((p) => [p, query?.[p]])))
    try {
      await api.download(`/export-templates/${tpl.key}/sample`)
    } catch (e) {
      toast.error(errorMessage(e))
    }
  }
  return (
    <>
      <input
        ref={file}
        type="file"
        accept=".xlsx,.xls,.ods"
        hidden
        onChange={(e) => {
          const f = e.target.files?.[0]
          if (f && importing.current) upload.mutate({ key: importing.current.key, f })
          e.target.value = ''
        }}
      />
      <DropdownMenu>
        <DropdownMenuTrigger render={<Button variant="outline" size="sm" disabled={upload.isPending} />}>
          <FileSpreadsheet /> {s.useTemplate} <ChevronDown className="opacity-60" />
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" className="w-60">
          {data.map((tpl, i) => (
            <DropdownMenuGroup key={tpl.key}>
              {i > 0 && <DropdownMenuSeparator />}
              <DropdownMenuLabel>{tpl.name}</DropdownMenuLabel>
              <DropdownMenuItem onClick={() => run(tpl, 'export')}><FileDown /> {t.common.export}</DropdownMenuItem>
              {tpl.can_import && (
                <>
                  <DropdownMenuItem onClick={() => run(tpl, 'sample')}><Download /> {s.sample}</DropdownMenuItem>
                  <DropdownMenuItem onClick={() => { importing.current = tpl; file.current?.click() }}><FileUp /> {s.import}</DropdownMenuItem>
                </>
              )}
            </DropdownMenuGroup>
          ))}
        </DropdownMenuContent>
      </DropdownMenu>
    </>
  )
}
