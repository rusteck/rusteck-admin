import { useQuery } from '@tanstack/react-query'
import { CircleAlert, CircleCheck, Info, Megaphone, X } from 'lucide-react'
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { api } from '@/lib/api'
import type { PluginModule } from '@/lib/plugin-slots'
import { cn } from '@/lib/utils'
import { type Level, type Notice, useNoticeT } from './messages'

export const LEVEL_STYLES: Record<Level, { box: string; icon: typeof Info }> = {
  info: { box: 'border-blue-500/30 bg-blue-500/5 [&_svg]:text-blue-600 dark:[&_svg]:text-blue-400', icon: Megaphone },
  success: { box: 'border-emerald-500/30 bg-emerald-500/5 [&_svg]:text-emerald-600 dark:[&_svg]:text-emerald-400', icon: CircleCheck },
  warning: { box: 'border-amber-500/40 bg-amber-500/5 [&_svg]:text-amber-600 dark:[&_svg]:text-amber-400', icon: Info },
  danger: { box: 'border-red-500/40 bg-red-500/5 [&_svg]:text-red-600 dark:[&_svg]:text-red-400', icon: CircleAlert },
}

const DISMISSED = 'notice:dismissed'

function NoticeBanner() {
  const t = useNoticeT()
  const { data = [] } = useQuery({ queryKey: ['notices', 'active'], queryFn: () => api.get<Notice[]>('/plugins/notice/active') })
  const [dismissed, setDismissed] = useState<number[]>(() => JSON.parse(sessionStorage.getItem(DISMISSED) ?? '[]'))
  const shown = data.filter((n) => !dismissed.includes(n.id))
  if (shown.length === 0) return null
  return (
    <div className="grid gap-2">
      {shown.map((n) => {
        const { box, icon: Icon } = LEVEL_STYLES[n.level] ?? LEVEL_STYLES.info
        return (
          <div key={n.id} role="status" className={cn('flex items-start gap-3 rounded-lg border px-4 py-3 text-sm', box)}>
            <Icon className="mt-0.5 size-4 shrink-0" />
            <div className="grid min-w-0 flex-1 gap-0.5">
              <span className="font-medium">{n.title}</span>
              {n.content && <span className="text-muted-foreground whitespace-pre-line">{n.content}</span>}
            </div>
            <Button
              variant="ghost"
              size="icon-xs"
              className="-mr-1 [&_svg]:text-muted-foreground!"
              aria-label={t.dismiss}
              title={t.dismiss}
              onClick={() => {
                const next = [...dismissed, n.id]
                sessionStorage.setItem(DISMISSED, JSON.stringify(next))
                setDismissed(next)
              }}
            >
              <X />
            </Button>
          </div>
        )
      })}
    </div>
  )
}

const plugin: PluginModule = { slots: { 'dashboard.top': NoticeBanner } }
export const { slots } = plugin
