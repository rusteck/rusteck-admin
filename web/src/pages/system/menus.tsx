import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { ChevronRight, ChevronsDownUp, ChevronsUpDown, MousePointerClick, Pencil, Plus, RotateCw } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { IconPicker } from '@/components/icon-picker'
import { ConfirmButton, Field, PageHeader, useForm } from '@/components/common'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Skeleton } from '@/components/ui/skeleton'
import { tableShape } from '@/lib/table-shape'
import { Switch } from '@/components/ui/switch'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { fmt, menuTitle, useT } from '@/i18n'
import { api } from '@/lib/api'
import { usePermission } from '@/lib/permission'
import { MenuIcon } from '@/lib/icons'
import { errorMessage, flattenMenus } from '@/lib/queries'
import { cn } from '@/lib/utils'
import type { MenuNode } from '@/lib/types'

type MenuType = 'directory' | 'menu' | 'link' | 'button'

const typeOf = (m: MenuNode): MenuType => (m.permission ? 'button' : m.link ? 'link' : m.component ? 'menu' : 'directory')

interface MenuForm {
  type: MenuType
  permission: string
  parent_id: number
  title: string
  path: string
  component: string
  icon: string
  sort: number
  hidden: boolean
  keep_alive: boolean
  link: string
  embed: boolean
  query: string
}

/** Menus in display order with their depth, excluding `exclude` and its subtree. */
function flatten(nodes: MenuNode[], exclude?: number, depth = 0): { node: MenuNode; depth: number }[] {
  return nodes
    .filter((n) => n.id !== exclude && !n.permission)
    .flatMap((n) => [{ node: n, depth }, ...flatten(n.children, exclude, depth + 1)])
}

/** Like `flatten`, but skips the children of collapsed menus. */
function visibleRows(nodes: MenuNode[], expanded: Set<number>, depth = 0): { node: MenuNode; depth: number }[] {
  return nodes.flatMap((n) => [
    { node: n, depth },
    ...(expanded.has(n.id) ? visibleRows(n.children, expanded, depth + 1) : []),
  ])
}

function MenuDialog({ menu, parentId, initialType, tree, onClose }: { menu: MenuNode | null; parentId: number; initialType: MenuType; tree: MenuNode[]; onClose: () => void }) {
  const t = useT()
  const queryClient = useQueryClient()
  const form = useForm<MenuForm>({
    type: menu ? typeOf(menu) : initialType,
    permission: menu?.permission ?? '',
    parent_id: menu?.parent_id ?? parentId,
    title: menu?.title ?? '',
    path: menu?.path ?? '',
    component: menu?.component ?? '',
    icon: menu?.icon ?? '',
    sort: menu?.sort ?? 0,
    hidden: menu?.hidden ?? false,
    keep_alive: menu?.keep_alive ?? false,
    link: menu?.link ?? '',
    embed: menu?.embed ?? false,
    query: menu?.query ?? '',
  })
  const parents = [
    { value: '0', label: t.menuAdmin.topLevel },
    ...flatten(tree, menu?.id).map(({ node, depth }) => ({ value: String(node.id), label: `${'   '.repeat(depth)}${menuTitle(t, node.title)}` })),
  ]
  const { type, ...fields } = form.value
  const body = {
    ...fields,
    component: type === 'menu' ? fields.component : '',
    permission: type === 'button' ? fields.permission : null,
    link: type === 'link' ? fields.link : null,
    embed: type === 'link' && fields.embed,
    query: type === 'menu' || type === 'link' ? fields.query : null,
    keep_alive: (type === 'menu' || (type === 'link' && fields.embed)) && fields.keep_alive,
  }
  const save = useMutation({
    mutationFn: () => (menu ? api.put(`/menus/${menu.id}`, body) : api.post('/menus', body)),
    onSuccess: () => {
      toast.success(menu ? t.common.updated : t.common.created_ok)
      queryClient.invalidateQueries({ queryKey: ['menus'] })
      queryClient.invalidateQueries({ queryKey: ['my-menus'] })
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{menu ? fmt(t.menuAdmin.edit, { name: menuTitle(t, menu.title) }) : t.menuAdmin.new}</DialogTitle>
        </DialogHeader>
        <form id="menu-form" className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
          <Field label={t.menuAdmin.type}>
            <ToggleGroup variant="outline" size="sm" value={[type]} onValueChange={(v) => v[0] && form.set('type', v[0] as MenuType)}>
              <ToggleGroupItem value="directory">{t.menuAdmin.typeDirectory}</ToggleGroupItem>
              <ToggleGroupItem value="menu">{t.menuAdmin.typeMenu}</ToggleGroupItem>
              <ToggleGroupItem value="link">{t.menuAdmin.typeLink}</ToggleGroupItem>
              <ToggleGroupItem value="button">{t.menuAdmin.typeButton}</ToggleGroupItem>
            </ToggleGroup>
          </Field>
          <Field label={t.menuAdmin.parent}>
            <Select items={parents} value={String(form.value.parent_id)} onValueChange={(v) => form.set('parent_id', Number(v ?? 0))}>
              <SelectTrigger className="w-full"><SelectValue /></SelectTrigger>
              <SelectContent>
                {parents.map((p) => <SelectItem key={p.value} value={p.value}>{p.label}</SelectItem>)}
              </SelectContent>
            </Select>
          </Field>
          {type === 'button' && form.value.parent_id === 0 && <p className="-mt-2 text-xs text-destructive">{t.menuAdmin.buttonParent}</p>}
          <div className="grid grid-cols-2 gap-4">
            <Field label={t.menuAdmin.titleLabel} htmlFor="m-title">
              <Input id="m-title" value={form.value.title} onChange={(e) => form.set('title', e.target.value)} required />
            </Field>
            {type === 'button' ? (
              <Field label={t.menuAdmin.sort} htmlFor="m-sort">
                <Input id="m-sort" type="number" value={form.value.sort} onChange={(e) => form.set('sort', Number(e.target.value))} />
              </Field>
            ) : (
            <Field label={t.menuAdmin.path} htmlFor="m-path">
              <Input id="m-path" className="font-mono" placeholder="/system/users" value={form.value.path} onChange={(e) => form.set('path', e.target.value)} required />
            </Field>
            )}
          </div>
          {type === 'button' ? (
            <Field label={t.menuAdmin.permission} htmlFor="m-perm">
              <Input id="m-perm" className="font-mono" placeholder="system:user:export" value={form.value.permission} onChange={(e) => form.set('permission', e.target.value)} required />
              <p className="text-xs text-muted-foreground">{t.menuAdmin.permissionHint}</p>
            </Field>
          ) : (
          <>
          <div className={cn('grid gap-4', type === 'menu' ? 'grid-cols-[1fr_6rem]' : 'grid-cols-[6rem]')}>
            {type === 'menu' && (
            <Field label={t.menuAdmin.component} htmlFor="m-component">
              <Input id="m-component" className="font-mono" placeholder="system/users" value={form.value.component} onChange={(e) => form.set('component', e.target.value)} required />
            </Field>
            )}
            <Field label={t.menuAdmin.sort} htmlFor="m-sort">
              <Input id="m-sort" type="number" value={form.value.sort} onChange={(e) => form.set('sort', Number(e.target.value))} />
            </Field>
          </div>
          {type === 'link' && (
            <div className="grid gap-2">
              <Field label={t.menuAdmin.link} htmlFor="m-link">
                <Input id="m-link" className="font-mono" placeholder="https://example.com" value={form.value.link} onChange={(e) => form.set('link', e.target.value)} required />
              </Field>
              <Label className="font-normal">
                <Switch checked={form.value.embed} onCheckedChange={(on) => form.set('embed', on)} />
                {t.menuAdmin.embedHint}
              </Label>
            </div>
          )}
          {(type === 'menu' || type === 'link') && (
            <Field label={t.menuAdmin.query} htmlFor="m-query">
              <Input id="m-query" className="font-mono" placeholder="status=1&type=a" value={form.value.query} onChange={(e) => form.set('query', e.target.value)} />
              <p className="text-xs text-muted-foreground">{t.menuAdmin.queryHint}</p>
            </Field>
          )}
          <Field label={t.menuAdmin.icon}>
            <IconPicker value={form.value.icon} onChange={(v) => form.set('icon', v)} />
          </Field>
          <Label className="font-normal">
            <Switch checked={form.value.hidden} onCheckedChange={(on) => form.set('hidden', on)} />
            {t.menuAdmin.hiddenHint}
          </Label>
          {(type === 'menu' || (type === 'link' && form.value.embed)) && (
            <Label className="font-normal">
              <Switch checked={form.value.keep_alive} onCheckedChange={(on) => form.set('keep_alive', on)} />
              {t.menuAdmin.keepAliveHint}
            </Label>
          )}
          </>
          )}
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
          <Button type="submit" form="menu-form" disabled={save.isPending}>{t.common.save}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default function MenusPage() {
  const t = useT()
  const queryClient = useQueryClient()
  const can = usePermission()
  const query = useQuery({ queryKey: ['menus'], queryFn: () => api.get<MenuNode[]>('/menus') })
  const tree = query.data ?? []
  // Open/closed per menu chosen by the user; by default directories are open and pages (with their buttons) closed.
  const [open, setOpen] = useState<Record<number, boolean>>({})
  const [editing, setEditing] = useState<{ menu: MenuNode | null; parentId: number; type: MenuType } | null>(null)
  const remove = useMutation({
    mutationFn: (id: number) => api.del(`/menus/${id}`),
    onSuccess: () => {
      toast.success(t.common.deleted)
      queryClient.invalidateQueries({ queryKey: ['menus'] })
      queryClient.invalidateQueries({ queryKey: ['my-menus'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const parents = flattenMenus(tree).filter((m) => m.children.length)
  const expanded = new Set(parents.filter((m) => open[m.id] ?? !m.component).map((m) => m.id))
  const rows = visibleRows(tree, expanded)
  const toggle = (id: number) => setOpen((s) => ({ ...s, [id]: !expanded.has(id) }))
  const setAll = (value: boolean) => setOpen(Object.fromEntries(parents.map((m) => [m.id, value])))

  return (
    <>
      <PageHeader title={t.menuAdmin.title} description={t.menuAdmin.description} />
      <Card>
        <CardContent className="grid gap-3">
          <div className="flex flex-wrap items-center gap-2">
            <Button variant="outline" size="sm" onClick={() => setAll(true)}>
              <ChevronsUpDown /> {t.menuAdmin.expandAll}
            </Button>
            <Button variant="outline" size="sm" onClick={() => setAll(false)}>
              <ChevronsDownUp /> {t.menuAdmin.collapseAll}
            </Button>
            <div className="ml-auto flex items-center gap-1">
              {can('system:menu:create') && (
                <Button size="sm" onClick={() => setEditing({ menu: null, parentId: 0, type: 'menu' })}>
                  <Plus /> {t.menuAdmin.new}
                </Button>
              )}
              <Button variant="ghost" size="icon-sm" onClick={() => query.refetch()} aria-label={t.common.refresh} title={t.common.refresh}>
                <RotateCw className={cn(query.isFetching && 'animate-spin')} />
              </Button>
            </div>
          </div>
          <div className="overflow-hidden rounded-lg border">
            <Table>
              <TableHeader className="bg-muted/50">
                <TableRow>
                  <TableHead>{t.menuAdmin.titleLabel}</TableHead>
                  <TableHead>{t.menuAdmin.path}</TableHead>
                  <TableHead>{t.menuAdmin.componentCol}</TableHead>
                  <TableHead className="w-16">{t.menuAdmin.sort}</TableHead>
                  <TableHead className="w-24">{t.menuAdmin.visibility}</TableHead>
                  <TableHead className="w-28 text-right">{t.common.actions}</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {query.isLoading &&
                  Array.from({ length: tableShape('menus').rows }, (_, i) => (
                    <TableRow key={i} style={{ height: tableShape('menus').rowHeight }}>
                      {Array.from({ length: 6 }, (_, j) => <TableCell key={j}><Skeleton className="h-4" style={{ width: `${[70, 55, 80, 45, 60][(i + j) % 5]}%` }} /></TableCell>)}
                    </TableRow>
                  ))}
                {rows.map(({ node, depth }) => (
                  <TableRow key={node.id} className="reveal">
                    <TableCell className="font-medium">
                      <span className="flex items-center gap-1.5" style={{ paddingLeft: depth * 24 }}>
                        {node.children.length ? (
                          <button type="button" onClick={() => toggle(node.id)} className="rounded-sm p-0.5 text-muted-foreground hover:bg-muted" aria-label={node.title}>
                            <ChevronRight className={cn('size-4 transition-transform', expanded.has(node.id) && 'rotate-90')} />
                          </button>
                        ) : (
                          <span className="w-5" />
                        )}
                        {node.permission ? <MousePointerClick className="size-4 text-muted-foreground" /> : <MenuIcon name={node.icon} className="size-4 text-muted-foreground" />}
                        <span className={cn(node.permission && 'font-normal text-muted-foreground')}>{menuTitle(t, node.title)}</span>
                      </span>
                    </TableCell>
                    <TableCell>
                      {node.permission ? (
                        <code className="rounded bg-primary/10 px-1.5 py-0.5 font-mono text-xs text-primary">{node.permission}</code>
                      ) : (
                        <code className="font-mono text-xs">{node.path}</code>
                      )}
                    </TableCell>
                    <TableCell>
                      {node.permission ? <Badge variant="secondary">{t.menuAdmin.typeButton}</Badge>
                        : node.link ? (
                          <span className="flex min-w-0 items-center gap-1.5">
                            <Badge variant="outline">{node.embed ? t.menuAdmin.embedded : t.menuAdmin.typeLink}</Badge>
                            <span className="truncate font-mono text-xs text-muted-foreground">{node.link}</span>
                          </span>
                        )
                        : node.component ? (
                          <span className="flex items-center gap-1.5">
                            <code className="font-mono text-xs">{node.component}</code>
                            {node.keep_alive && <Badge variant="secondary" className="h-4 px-1 text-[10px]">{t.menuAdmin.cached}</Badge>}
                          </span>
                        ) : <Badge variant="outline">{t.menuAdmin.typeDirectory}</Badge>}
                    </TableCell>
                    <TableCell className="tabular-nums">{node.sort}</TableCell>
                    <TableCell>{node.permission ? null : node.hidden ? <Badge variant="outline">{t.common.hidden}</Badge> : <Badge variant="secondary">{t.common.visible}</Badge>}</TableCell>
                    <TableCell className="text-right">
                      <div className="flex justify-end">
                        {can('system:menu:create') && !node.permission && (
                          <Button variant="ghost" size="icon-sm" aria-label={t.menuAdmin.addChild} title={t.menuAdmin.addChild} onClick={() => setEditing({ menu: null, parentId: node.id, type: node.component ? 'button' : 'menu' })}>
                            <Plus />
                          </Button>
                        )}
                        {can('system:menu:edit') && (
                          <Button variant="ghost" size="icon-sm" aria-label={t.common.edit} title={t.common.edit} onClick={() => setEditing({ menu: node, parentId: node.parent_id, type: typeOf(node) })}>
                            <Pencil />
                          </Button>
                        )}
                        {can('system:menu:delete') && <ConfirmButton
                          title={fmt(t.menuAdmin.deleteConfirm, { name: menuTitle(t, node.title) })}
                          description={node.children.length ? t.menuAdmin.deleteChildrenFirst : t.menuAdmin.deleteHint}
                          disabled={node.children.length > 0}
                          onConfirm={() => remove.mutate(node.id)}
                        />}
                      </div>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </div>
        </CardContent>
      </Card>
      {editing && <MenuDialog menu={editing.menu} parentId={editing.parentId} initialType={editing.type} tree={tree} onClose={() => setEditing(null)} />}
    </>
  )
}
