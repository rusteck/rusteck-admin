import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Pencil, Plus } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { ConfirmButton, EmptyRow, Field, PageHeader, useForm } from '@/components/common'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { api } from '@/lib/api'
import { ICONS, MenuIcon } from '@/lib/icons'
import { errorMessage } from '@/lib/queries'
import type { MenuNode } from '@/lib/types'

interface MenuForm {
  parent_id: number
  title: string
  path: string
  component: string
  icon: string
  sort: number
  hidden: boolean
}

/** Menus in display order with their depth, excluding `exclude` and its subtree. */
function flatten(nodes: MenuNode[], exclude?: number, depth = 0): { node: MenuNode; depth: number }[] {
  return nodes
    .filter((n) => n.id !== exclude)
    .flatMap((n) => [{ node: n, depth }, ...flatten(n.children, exclude, depth + 1)])
}

function MenuDialog({ menu, parentId, tree, onClose }: { menu: MenuNode | null; parentId: number; tree: MenuNode[]; onClose: () => void }) {
  const queryClient = useQueryClient()
  const form = useForm<MenuForm>({
    parent_id: menu?.parent_id ?? parentId,
    title: menu?.title ?? '',
    path: menu?.path ?? '',
    component: menu?.component ?? '',
    icon: menu?.icon ?? '',
    sort: menu?.sort ?? 0,
    hidden: menu?.hidden ?? false,
  })
  const parents = [{ value: '0', label: '— Top level —' }, ...flatten(tree, menu?.id).map(({ node, depth }) => ({ value: String(node.id), label: `${'  '.repeat(depth)}${node.title}` }))]
  const icons = [{ value: '', label: 'None' }, ...Object.keys(ICONS).map((name) => ({ value: name, label: name }))]
  const save = useMutation({
    mutationFn: () => (menu ? api.put(`/menus/${menu.id}`, form.value) : api.post('/menus', form.value)),
    onSuccess: () => {
      toast.success(menu ? 'Menu updated' : 'Menu created')
      queryClient.invalidateQueries({ queryKey: ['menus'] })
      queryClient.invalidateQueries({ queryKey: ['my-menus'] })
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{menu ? `Edit ${menu.title}` : 'New menu'}</DialogTitle>
        </DialogHeader>
        <form id="menu-form" className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
          <Field label="Parent">
            <Select items={parents} value={String(form.value.parent_id)} onValueChange={(v) => form.set('parent_id', Number(v ?? 0))}>
              <SelectTrigger className="w-full"><SelectValue /></SelectTrigger>
              <SelectContent>
                {parents.map((p) => <SelectItem key={p.value} value={p.value}>{p.label}</SelectItem>)}
              </SelectContent>
            </Select>
          </Field>
          <div className="grid grid-cols-2 gap-4">
            <Field label="Title" htmlFor="m-title">
              <Input id="m-title" value={form.value.title} onChange={(e) => form.set('title', e.target.value)} required />
            </Field>
            <Field label="Path" htmlFor="m-path">
              <Input id="m-path" className="font-mono" placeholder="/system/users" value={form.value.path} onChange={(e) => form.set('path', e.target.value)} required />
            </Field>
          </div>
          <Field label="Component (src/pages/…; empty for a directory)" htmlFor="m-component">
            <Input id="m-component" className="font-mono" placeholder="system/users" value={form.value.component} onChange={(e) => form.set('component', e.target.value)} />
          </Field>
          <div className="grid grid-cols-2 gap-4">
            <Field label="Icon">
              <Select items={icons} value={form.value.icon} onValueChange={(v) => form.set('icon', v ?? '')}>
                <SelectTrigger className="w-full">
                  <MenuIcon name={form.value.icon} />
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {icons.map((i) => (
                    <SelectItem key={i.value} value={i.value}>
                      <MenuIcon name={i.value} /> {i.label}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </Field>
            <Field label="Sort" htmlFor="m-sort">
              <Input id="m-sort" type="number" value={form.value.sort} onChange={(e) => form.set('sort', Number(e.target.value))} />
            </Field>
          </div>
          <Label className="font-normal">
            <Switch checked={form.value.hidden} onCheckedChange={(on) => form.set('hidden', on)} />
            Hidden from the sidebar (still routable)
          </Label>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>Cancel</Button>
          <Button type="submit" form="menu-form" disabled={save.isPending}>Save</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default function MenusPage() {
  const queryClient = useQueryClient()
  const { data: tree = [], isLoading } = useQuery({ queryKey: ['menus'], queryFn: () => api.get<MenuNode[]>('/menus') })
  const [editing, setEditing] = useState<{ menu: MenuNode | null; parentId: number } | null>(null)
  const remove = useMutation({
    mutationFn: (id: number) => api.del(`/menus/${id}`),
    onSuccess: () => {
      toast.success('Menu deleted')
      queryClient.invalidateQueries({ queryKey: ['menus'] })
      queryClient.invalidateQueries({ queryKey: ['my-menus'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const rows = flatten(tree)

  return (
    <>
      <PageHeader title="Menus" description="The sidebar and the pages behind it. Grant menus to roles under Roles.">
        <Button onClick={() => setEditing({ menu: null, parentId: 0 })}>
          <Plus /> New menu
        </Button>
      </PageHeader>
      <Card>
        <CardContent>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Title</TableHead>
                <TableHead>Path</TableHead>
                <TableHead>Component</TableHead>
                <TableHead>Sort</TableHead>
                <TableHead>Visibility</TableHead>
                <TableHead className="w-28 text-right">Actions</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {!rows.length && <EmptyRow cols={6} loading={isLoading} />}
              {rows.map(({ node, depth }) => (
                  <TableRow key={node.id}>
                    <TableCell className="font-medium">
                      <span className="flex items-center gap-2" style={{ paddingLeft: depth * 24 }}>
                        <MenuIcon name={node.icon} className="size-4 text-muted-foreground" />
                        {node.title}
                      </span>
                    </TableCell>
                    <TableCell><code className="font-mono text-xs">{node.path}</code></TableCell>
                    <TableCell>
                      {node.component ? <code className="font-mono text-xs">{node.component}</code> : <Badge variant="outline">directory</Badge>}
                    </TableCell>
                    <TableCell>{node.sort}</TableCell>
                    <TableCell>{node.hidden ? <Badge variant="outline">Hidden</Badge> : <Badge variant="secondary">Visible</Badge>}</TableCell>
                    <TableCell className="text-right">
                      <Button variant="ghost" size="icon-sm" aria-label="Add child" onClick={() => setEditing({ menu: null, parentId: node.id })}>
                        <Plus />
                      </Button>
                      <Button variant="ghost" size="icon-sm" aria-label="Edit" onClick={() => setEditing({ menu: node, parentId: node.parent_id })}>
                        <Pencil />
                      </Button>
                      <ConfirmButton
                        title={`Delete ${node.title}?`}
                        description={node.children.length ? 'Delete its child menus first.' : 'Roles lose access to this menu.'}
                        disabled={node.children.length > 0}
                        onConfirm={() => remove.mutate(node.id)}
                      />
                    </TableCell>
                  </TableRow>
              ))}
            </TableBody>
          </Table>
        </CardContent>
      </Card>
      {editing && <MenuDialog menu={editing.menu} parentId={editing.parentId} tree={tree} onClose={() => setEditing(null)} />}
    </>
  )
}
