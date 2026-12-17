import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { CheckCheck, Trash2 } from 'lucide-react'
import { useState } from 'react'
import { useNavigate } from 'react-router'
import { toast } from 'sonner'
import { PageHeader, Pager } from '@/components/common'
import { NotificationItem } from '@/components/notification-item'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Tabs, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { useT } from '@/i18n'
import { api } from '@/lib/api'
import { type Notification, notificationAction, useUnread } from '@/lib/notifications'
import { errorMessage } from '@/lib/queries'
import type { Page } from '@/lib/types'

const PAGE_SIZE = 20

/** Every notification of the signed-in user. */
export function NotificationsPage() {
  const t = useT()
  const s = t.notifications
  const navigate = useNavigate()
  const queryClient = useQueryClient()
  const unread = useUnread()
  const [tab, setTab] = useState('all')
  const [page, setPage] = useState(1)
  const { data } = useQuery({
    queryKey: ['notifications', 'page', tab, page],
    queryFn: () => api.get<Page<Notification>>('/notifications', { page, page_size: PAGE_SIZE, unread: tab === 'unread' ? 'true' : undefined }),
    placeholderData: keepPreviousData,
  })
  const options = {
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ['notifications'] }),
    onError: (e: unknown) => toast.error(errorMessage(e)),
  }
  const markRead = useMutation({ mutationFn: (ids?: number[]) => api.put('/notifications/read', { ids }), ...options })
  const remove = useMutation({ mutationFn: (id: number) => api.del('/notifications', { ids: [id] }), ...options })
  return (
    <>
      <PageHeader title={s.title} description={s.description}>
        <Button variant="outline" size="sm" disabled={!unread || markRead.isPending} onClick={() => markRead.mutate(undefined)}><CheckCheck /> {s.markAllRead}</Button>
      </PageHeader>
      <Card>
        <CardContent className="grid gap-3">
          <Tabs value={tab} onValueChange={(v) => { setTab(String(v)); setPage(1) }}>
            <TabsList>
              <TabsTrigger value="all">{t.common.all}</TabsTrigger>
              <TabsTrigger value="unread">{s.unread}{unread > 0 && ` (${unread})`}</TabsTrigger>
            </TabsList>
          </Tabs>
          <ul className="divide-y">
            {data?.list.map((n) => (
              <li key={n.id} className="flex items-center gap-1 py-1">
                <NotificationItem
                  item={n}
                  full
                  onClick={() => {
                    if (!n.read) markRead.mutate([n.id])
                    notificationAction(n, navigate)?.()
                  }}
                />
                <Button variant="ghost" size="icon-sm" aria-label={t.common.delete} title={t.common.delete} onClick={() => remove.mutate(n.id)}><Trash2 /></Button>
              </li>
            ))}
          </ul>
          {data && !data.list.length && <p className="py-16 text-center text-sm text-muted-foreground">{s.empty}</p>}
          <Pager page={page} pageSize={PAGE_SIZE} total={data?.total ?? 0} onChange={setPage} />
        </CardContent>
      </Card>
    </>
  )
}
