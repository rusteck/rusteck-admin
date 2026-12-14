import { useQuery } from '@tanstack/react-query'
import { ListTree, ScrollText, ShieldCheck, Users, Webhook } from 'lucide-react'
import { PageHeader } from '@/components/common'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { api } from '@/lib/api'
import { useMe } from '@/lib/queries'
import type { Stats } from '@/lib/types'

const CARDS = [
  { key: 'users', label: 'Users', icon: Users },
  { key: 'roles', label: 'Roles', icon: ShieldCheck },
  { key: 'menus', label: 'Menus', icon: ListTree },
  { key: 'apis', label: 'APIs', icon: Webhook },
  { key: 'operation_logs', label: 'Operation logs', icon: ScrollText },
] as const

export default function DashboardPage() {
  const { data: me } = useMe()
  const { data: stats } = useQuery({ queryKey: ['stats'], queryFn: () => api.get<Stats>('/dashboard/stats') })
  return (
    <>
      <PageHeader title={`Welcome back, ${me?.nickname ?? ''}`} description="An overview of this installation." />
      <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-5">
        {CARDS.map(({ key, label, icon: Icon }) => (
          <Card key={key}>
            <CardHeader className="flex flex-row items-center justify-between">
              <CardDescription>{label}</CardDescription>
              <Icon className="size-4 text-muted-foreground" />
            </CardHeader>
            <CardContent>
              <p className="text-3xl font-semibold tabular-nums">{stats?.[key] ?? '–'}</p>
            </CardContent>
          </Card>
        ))}
      </div>
      <Card className="mt-6">
        <CardHeader>
          <CardTitle>Getting started</CardTitle>
          <CardDescription>How access works in rusteck</CardDescription>
        </CardHeader>
        <CardContent className="space-y-2 text-sm text-muted-foreground">
          <p>1. Add a page as <code className="font-mono">web/src/pages/&lt;name&gt;.tsx</code>, then register it under System → Menus with component <code className="font-mono">&lt;name&gt;</code>.</p>
          <p>2. Add an Axum handler with <code className="font-mono">#[utoipa::path]</code>; on restart (or System → APIs → Sync) it appears in the API list.</p>
          <p>3. Grant menus and APIs to roles under System → Roles. The <code className="font-mono">admin</code> role can call every API.</p>
        </CardContent>
      </Card>
    </>
  )
}
