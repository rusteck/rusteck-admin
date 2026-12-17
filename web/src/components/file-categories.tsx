import { useMutation, useQueryClient } from '@tanstack/react-query'
import { ChevronRight, Ellipsis, Folder, FolderOpen, FolderPlus, Inbox, Layers, Pencil, Trash2 } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { Field } from '@/components/common'
import {
  AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle,
} from '@/components/ui/alert-dialog'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import { Input } from '@/components/ui/input'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Skeleton } from '@/components/ui/skeleton'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { type CategoryFilter, type FileCategory, flatten, useFileCategories } from '@/lib/file-categories'
import { errorMessage } from '@/lib/queries'
import { cn } from '@/lib/utils'

/** Files in a category and everything under it. */
function totalOf(list: FileCategory[], id: number): number {
  const own = list.find((c) => c.id === id)?.files ?? 0
  return own + list.filter((c) => c.parent_id === id).reduce((n, c) => n + totalOf(list, c.id), 0)
}

/** Parent choices for a category: everything except itself and what's under it. */
function parentOptions(list: FileCategory[], editing: FileCategory | null) {
  const excluded = new Set<number>()
  if (editing) {
    const mark = (id: number) => {
      excluded.add(id)
      list.filter((c) => c.parent_id === id).forEach((c) => mark(c.id))
    }
    mark(editing.id)
  }
  return flatten(list).filter(({ category }) => !excluded.has(category.id))
}

export function CategorySelect({
  value, onChange, id, rootLabel,
}: { value: string; onChange: (v: string) => void; id?: string; rootLabel: string }) {
  const { data } = useFileCategories()
  const rows = flatten(data?.list ?? [])
  const items = [{ value: 'none', label: rootLabel }, ...rows.map(({ category }) => ({ value: String(category.id), label: category.name }))]
  return (
    <Select items={items} value={value} onValueChange={(v) => onChange(String(v))}>
      <SelectTrigger id={id} className="w-full"><SelectValue /></SelectTrigger>
      <SelectContent>
        <SelectItem value="none">{rootLabel}</SelectItem>
        {rows.map(({ category, depth }) => (
          <SelectItem key={category.id} value={String(category.id)}>
            <span style={{ paddingLeft: depth * 12 }}>{category.name}</span>
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  )
}

function CategoryDialog({
  editing, parentId, onClose,
}: { editing: FileCategory | null; parentId: number | null; onClose: () => void }) {
  const t = useT()
  const s = t.fileCategories
  const queryClient = useQueryClient()
  const { data } = useFileCategories()
  const [name, setName] = useState(editing?.name ?? '')
  const [parent, setParent] = useState(String(editing ? (editing.parent_id ?? 'none') : (parentId ?? 'none')))
  const options = parentOptions(data?.list ?? [], editing)
  const items = [{ value: 'none', label: s.topLevel }, ...options.map(({ category }) => ({ value: String(category.id), label: category.name }))]
  const save = useMutation({
    mutationFn: () => {
      const body = { name, parent_id: parent === 'none' ? null : Number(parent), sort: editing?.sort ?? 0 }
      return editing ? api.put(`/file-categories/${editing.id}`, body) : api.post('/file-categories', body)
    },
    onSuccess: () => {
      toast.success(editing ? t.common.updated : t.common.created_ok)
      queryClient.invalidateQueries({ queryKey: ['file-categories'] })
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-sm">
        <DialogHeader><DialogTitle>{editing ? s.edit : s.new}</DialogTitle></DialogHeader>
        <form id="category-form" className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
          <Field label={s.name} htmlFor="cat-name">
            <Input id="cat-name" value={name} onChange={(e) => setName(e.target.value)} maxLength={50} required autoFocus />
          </Field>
          <Field label={s.parent} htmlFor="cat-parent">
            <Select items={items} value={parent} onValueChange={(v) => setParent(String(v))}>
              <SelectTrigger id="cat-parent" className="w-full"><SelectValue /></SelectTrigger>
              <SelectContent>
                <SelectItem value="none">{s.topLevel}</SelectItem>
                {options.map(({ category, depth }) => (
                  <SelectItem key={category.id} value={String(category.id)}>
                    <span style={{ paddingLeft: depth * 12 }}>{category.name}</span>
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </Field>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
          <Button type="submit" form="category-form" disabled={save.isPending}>{t.common.save}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function Row({
  icon: Icon, label, count, active, depth = 0, onClick, toggle, open, menu,
}: {
  icon: React.ComponentType<{ className?: string }>
  label: string
  count: number
  active: boolean
  depth?: number
  onClick: () => void
  toggle?: () => void
  open?: boolean
  menu?: React.ReactNode
}) {
  return (
    <div
      className={cn(
        'group flex h-8 items-center gap-1 rounded-md pr-1 text-sm transition-colors',
        active ? 'bg-accent font-medium text-accent-foreground' : 'hover:bg-accent/60',
      )}
      style={{ paddingLeft: 4 + depth * 14 }}
    >
      {toggle ? (
        <button type="button" onClick={toggle} className="grid size-5 shrink-0 place-items-center rounded text-muted-foreground hover:text-foreground" aria-expanded={open}>
          <ChevronRight className={cn('size-3.5 transition-transform', open && 'rotate-90')} />
        </button>
      ) : (
        <span className="size-5 shrink-0" />
      )}
      <button type="button" onClick={onClick} className="flex min-w-0 flex-1 items-center gap-2 text-left">
        <Icon className="size-4 shrink-0 text-muted-foreground" />
        <span className="truncate">{label}</span>
      </button>
      <span className={cn('text-xs text-muted-foreground tabular-nums', menu && 'group-hover:hidden group-focus-within:hidden')}>{count}</span>
      {menu && <div className="hidden group-hover:block group-focus-within:block">{menu}</div>}
    </div>
  )
}

/** The media library's category tree; picking one filters the file list. */
export function FileCategoryPanel({
  value, onChange, editable, className,
}: { value: CategoryFilter; onChange: (v: CategoryFilter) => void; editable: boolean; className?: string }) {
  const t = useT()
  const s = t.fileCategories
  const queryClient = useQueryClient()
  const { data, isLoading } = useFileCategories()
  const [closed, setClosed] = useState<Set<number>>(new Set())
  const [dialog, setDialog] = useState<{ editing: FileCategory | null; parentId: number | null } | null>(null)
  const [deleting, setDeleting] = useState<FileCategory | null>(null)
  const list = data?.list ?? []
  const all = list.reduce((n, c) => n + c.files, 0) + (data?.uncategorised ?? 0)
  const remove = useMutation({
    mutationFn: (c: FileCategory) => api.del(`/file-categories/${c.id}`),
    onSuccess: (_, c) => {
      toast.success(t.common.deleted)
      if (value === String(c.id)) onChange(c.parent_id === null ? '' : `${c.parent_id}`)
      queryClient.invalidateQueries({ queryKey: ['file-categories'] })
      queryClient.invalidateQueries({ queryKey: ['files'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const visible = flatten(list).filter(({ category }) => {
    for (let p = category.parent_id; p !== null; p = list.find((c) => c.id === p)?.parent_id ?? null) {
      if (closed.has(p)) return false
    }
    return true
  })
  const menu = (c: FileCategory) => (
    <DropdownMenu>
      <DropdownMenuTrigger render={<Button variant="ghost" size="icon-xs" aria-label={t.common.actions} />}><Ellipsis /></DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-40">
        <DropdownMenuItem onClick={() => setDialog({ editing: null, parentId: c.id })}><FolderPlus /> {s.newChild}</DropdownMenuItem>
        <DropdownMenuItem onClick={() => setDialog({ editing: c, parentId: null })}><Pencil /> {s.edit}</DropdownMenuItem>
        <DropdownMenuSeparator />
        <DropdownMenuItem variant="destructive" onClick={() => setDeleting(c)}>
          <Trash2 /> {t.common.delete}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  )
  return (
    <Card className={cn('gap-3', className)}>
      <CardHeader className="flex items-center justify-between">
        <CardTitle className="text-sm">{s.title}</CardTitle>
        {editable && (
          <Button variant="ghost" size="icon-xs" aria-label={s.new} title={s.new} onClick={() => setDialog({ editing: null, parentId: null })}>
            <FolderPlus />
          </Button>
        )}
      </CardHeader>
      <CardContent className="grid gap-0.5">
        <Row icon={Layers} label={s.all} count={all} active={value === ''} onClick={() => onChange('')} />
        <Row icon={Inbox} label={s.uncategorised} count={data?.uncategorised ?? 0} active={value === 'none'} onClick={() => onChange('none')} />
        {isLoading && Array.from({ length: 2 }, (_, i) => <Skeleton key={i} className="h-8 w-full" />)}
        {visible.map(({ category: c, depth }) => {
          const hasChildren = list.some((x) => x.parent_id === c.id)
          const open = !closed.has(c.id)
          const active = value === String(c.id)
          return (
            <Row
              key={c.id}
              icon={active ? FolderOpen : Folder}
              label={c.name}
              count={totalOf(list, c.id)}
              active={active}
              depth={depth}
              onClick={() => onChange(`${c.id}`)}
              open={open}
              toggle={hasChildren ? () => setClosed((s) => { const n = new Set(s); if (n.has(c.id)) n.delete(c.id); else n.add(c.id); return n }) : undefined}
              menu={editable ? menu(c) : undefined}
            />
          )
        })}
        {!isLoading && list.length === 0 && editable && (
          <button type="button" onClick={() => setDialog({ editing: null, parentId: null })} className="mt-1 rounded-md border border-dashed px-3 py-2 text-left text-xs text-muted-foreground hover:bg-accent/50">
            {s.emptyHint}
          </button>
        )}
      </CardContent>
      {dialog && <CategoryDialog editing={dialog.editing} parentId={dialog.parentId} onClose={() => setDialog(null)} />}
      <AlertDialog open={!!deleting} onOpenChange={(open) => !open && setDeleting(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{fmt(s.deleteConfirm, { name: deleting?.name ?? '' })}</AlertDialogTitle>
            <AlertDialogDescription>{s.deleteHint}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>{t.common.cancel}</AlertDialogCancel>
            <AlertDialogAction variant="destructive" onClick={() => { if (deleting) remove.mutate(deleting); setDeleting(null) }}>
              {t.common.delete}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </Card>
  )
}
