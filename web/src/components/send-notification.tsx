import { useMutation } from '@tanstack/react-query'
import { Send } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { Field, useForm } from '@/components/common'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Textarea } from '@/components/ui/textarea'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import type { Level } from '@/lib/notifications'
import { errorMessage } from '@/lib/queries'
import type { Role } from '@/lib/types'

/** Sends a notification to `userIds`, or without them to everyone or to chosen roles. */
export function SendNotificationDialog({ userIds, roles, onClose }: { userIds?: number[]; roles: Role[]; onClose: () => void }) {
  const t = useT()
  const s = t.notifications
  const form = useForm({ title: '', body: '', link: '', level: 'info' as Level })
  const [to, setTo] = useState<'all' | 'roles'>('all')
  const [roleIds, setRoleIds] = useState<number[]>([])
  const send = useMutation({
    mutationFn: () =>
      api.post<number>('/notifications/send', {
        ...form.value,
        ...(userIds ? { user_ids: userIds } : to === 'all' ? { all: true } : { role_ids: roleIds }),
      }),
    onSuccess: (count) => {
      toast.success(fmt(s.sent, { count }))
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const levels = (['info', 'success', 'warning', 'error'] as const).map((value) => ({ value, label: s.levels[value] }))
  const targets = [{ value: 'all', label: s.everyone }, { value: 'roles', label: s.byRole }]
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent>
        <DialogHeader><DialogTitle>{s.send}</DialogTitle></DialogHeader>
        <form id="notify-form" className="grid gap-4" onSubmit={(e) => { e.preventDefault(); send.mutate() }}>
          {userIds ? (
            <p className="text-sm text-muted-foreground">{fmt(s.toSelected, { count: userIds.length })}</p>
          ) : (
            <Field label={s.to}>
              <Select items={targets} value={to} onValueChange={(v) => setTo(v as typeof to)}>
                <SelectTrigger className="w-full"><SelectValue /></SelectTrigger>
                <SelectContent>{targets.map((x) => <SelectItem key={x.value} value={x.value}>{x.label}</SelectItem>)}</SelectContent>
              </Select>
              {to === 'roles' && (
                <div className="flex flex-wrap gap-4 pt-1">
                  {roles.map((r) => (
                    <Label key={r.id} className="font-normal">
                      <Checkbox checked={roleIds.includes(r.id)} onCheckedChange={(on) => setRoleIds((ids) => (on ? [...ids, r.id] : ids.filter((id) => id !== r.id)))} />
                      {r.name}
                    </Label>
                  ))}
                </div>
              )}
            </Field>
          )}
          <div className="grid grid-cols-[1fr_8rem] gap-4">
            <Field label={s.titleField} htmlFor="n-title">
              <Input id="n-title" maxLength={200} required value={form.value.title} onChange={(e) => form.set('title', e.target.value)} />
            </Field>
            <Field label={s.level}>
              <Select items={levels} value={form.value.level} onValueChange={(v) => form.set('level', v as Level)}>
                <SelectTrigger className="w-full"><SelectValue /></SelectTrigger>
                <SelectContent>{levels.map((l) => <SelectItem key={l.value} value={l.value}>{l.label}</SelectItem>)}</SelectContent>
              </Select>
            </Field>
          </div>
          <Field label={s.body} htmlFor="n-body">
            <Textarea id="n-body" rows={4} value={form.value.body} onChange={(e) => form.set('body', e.target.value)} />
          </Field>
          <Field label={s.link} htmlFor="n-link" hint={s.linkHint}>
            <Input id="n-link" placeholder="/dashboard" value={form.value.link} onChange={(e) => form.set('link', e.target.value)} />
          </Field>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
          <Button type="submit" form="notify-form" disabled={send.isPending || (!userIds && to === 'roles' && !roleIds.length)}><Send /> {s.sendNow}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
