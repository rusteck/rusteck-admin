import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Bell } from 'lucide-react'
import { useState } from 'react'
import { useNavigate } from 'react-router'
import { toast } from 'sonner'
import { NotificationItem } from '@/components/notification-item'
import { Button } from '@/components/ui/button'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { type Notification, notificationAction, useNotificationStream, useUnread } from '@/lib/notifications'
import { errorMessage } from '@/lib/queries'
import type { Page } from '@/lib/types'

export function NotificationBell() {
  const t = useT()
  const s = t.notifications
  useNotificationStream()
  const unread = useUnread()
  const navigate = useNavigate()
  const queryClient = useQueryClient()
  const [open, setOpen] = useState(false)
  const { data } = useQuery({
    queryKey: ['notifications', 'bell'],
    queryFn: () => api.get<Page<Notification>>('/notifications', { page: 1, page_size: 8 }),
    enabled: open,
  })
  const markRead = useMutation({
    mutationFn: (ids?: number[]) => api.put('/notifications/read', { ids }),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ['notifications'] }),
    onError: (e) => toast.error(errorMessage(e)),
  })
  const label = unread ? fmt(s.unreadCount, { count: unread }) : s.title
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger render={<Button variant="ghost" size="icon" className="relative" aria-label={label} title={label} />}>
        <Bell />
        {unread > 0 && (
          <span className="absolute -top-0.5 -right-0.5 grid h-4 min-w-4 place-items-center rounded-full bg-destructive px-1 text-[0.625rem] leading-none font-medium text-white">
            {unread > 99 ? '99+' : unread}
          </span>
        )}
      </PopoverTrigger>
      <PopoverContent align="end" className="w-88 max-w-[calc(100vw-1rem)] gap-0 p-0">
        <div className="flex items-center justify-between border-b px-4 py-2">
          <span className="text-sm font-medium">{s.title}</span>
          <Button variant="ghost" size="sm" disabled={!unread || markRead.isPending} onClick={() => markRead.mutate(undefined)}>{s.markAllRead}</Button>
        </div>
        <div className="max-h-96 overflow-y-auto p-1">
          {data?.list.map((n) => (
            <NotificationItem
              key={n.id}
              item={n}
              onClick={() => {
                if (!n.read) markRead.mutate([n.id])
                const run = notificationAction(n, navigate)
                if (run) {
                  setOpen(false)
                  run()
                }
              }}
            />
          ))}
          {data && !data.list.length && <p className="py-10 text-center text-sm text-muted-foreground">{s.empty}</p>}
        </div>
        <div className="border-t p-1">
          <Button variant="ghost" size="sm" className="w-full" onClick={() => { setOpen(false); navigate('/notifications') }}>{s.viewAll}</Button>
        </div>
      </PopoverContent>
    </Popover>
  )
}
