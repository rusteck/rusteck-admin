import { CircleAlert, CircleCheck, Info, TriangleAlert } from 'lucide-react'
import { formatTime } from '@/lib/queries'
import { type Level, type Notification, notificationTitle } from '@/lib/notifications'
import { cn } from '@/lib/utils'

const ICON: Record<Level, [typeof Info, string]> = {
  info: [Info, 'text-sky-600 dark:text-sky-400'],
  success: [CircleCheck, 'text-emerald-600 dark:text-emerald-400'],
  warning: [TriangleAlert, 'text-amber-600 dark:text-amber-400'],
  error: [CircleAlert, 'text-destructive'],
}

/** One notification: icon, title, text, time; unread ones carry a dot. */
export function NotificationItem({ item, onClick, full }: { item: Notification; onClick: () => void; full?: boolean }) {
  const [Icon, color] = ICON[item.level] ?? ICON.info
  return (
    <button type="button" onClick={onClick} className="flex w-full min-w-0 items-start gap-3 rounded-md px-3 py-2.5 text-left text-sm outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring">
      <Icon className={cn('mt-0.5 size-4 shrink-0', color)} />
      <span className="grid min-w-0 flex-1 gap-0.5">
        <span className={cn('truncate', !item.read && 'font-medium')}>{notificationTitle(item)}</span>
        {item.body && <span className={cn('break-words whitespace-pre-wrap text-muted-foreground', !full && 'line-clamp-2')}>{item.body}</span>}
        <span className="text-xs text-muted-foreground">
          {item.sender && `${item.sender} · `}{formatTime(item.created_at)}
        </span>
      </span>
      {!item.read && <span className="mt-1.5 size-2 shrink-0 rounded-full bg-primary" />}
    </button>
  )
}
