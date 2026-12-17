import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Archive, Check, Copy, ExternalLink, FileText, Film, FolderInput, Music, Pencil, Trash2, Upload } from 'lucide-react'
import { useRef, useState } from 'react'
import { toast } from 'sonner'
import { ConfirmButton, Field, PageHeader } from '@/components/common'
import { type Column, DataTable, usePaging } from '@/components/data-table'
import { CategorySelect, FileCategoryPanel } from '@/components/file-categories'
import { FilterSelect } from '@/components/filter-select'
import { SearchInput } from '@/components/search-input'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Checkbox } from '@/components/ui/checkbox'
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { fmt, useT } from '@/i18n'
import { api } from '@/lib/api'
import { CHUNK_SIZE, uploadChunked } from '@/lib/chunked-upload'
import type { CategoryFilter } from '@/lib/file-categories'
import { formatBytes } from '@/lib/format'
import { usePermission } from '@/lib/permission'
import { errorMessage, formatTime } from '@/lib/queries'
import type { Page } from '@/lib/types'
import { cn } from '@/lib/utils'

export interface StoredFile {
  id: number
  name: string
  url: string
  ext: string
  kind: 'image' | 'document' | 'video' | 'audio' | 'archive'
  mime: string
  size: number
  uploader: string | null
  category_id: number | null
  created_at: string
}

const KIND_ICONS = { document: FileText, video: Film, audio: Music, archive: Archive, image: FileText }

function Thumb({ file, className }: { file: StoredFile; className?: string }) {
  if (file.kind === 'image') {
    return <img src={file.url} alt="" loading="lazy" className={cn('size-full object-cover', className)} />
  }
  const Icon = KIND_ICONS[file.kind]
  return (
    <div className={cn('grid size-full place-items-center bg-muted/60 text-muted-foreground', className)}>
      <div className="grid justify-items-center gap-1">
        <Icon className="size-8" strokeWidth={1.5} />
        <span className="font-mono text-[10px] uppercase">{file.ext}</span>
      </div>
    </div>
  )
}

function useCopy() {
  const t = useT()
  const [copied, setCopied] = useState<number | null>(null)
  return {
    copied,
    copy: (file: StoredFile) => {
      navigator.clipboard.writeText(new URL(file.url, location.origin).href)
      setCopied(file.id)
      toast.success(t.files.linkCopied)
      setTimeout(() => setCopied(null), 1500)
    },
  }
}

function RenameDialog({ file, onClose }: { file: StoredFile; onClose: () => void }) {
  const t = useT()
  const queryClient = useQueryClient()
  const [name, setName] = useState(file.name)
  const save = useMutation({
    mutationFn: () => api.put(`/files/${file.id}`, { name }),
    onSuccess: () => {
      toast.success(t.common.updated)
      queryClient.invalidateQueries({ queryKey: ['files'] })
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-sm">
        <DialogHeader><DialogTitle>{t.files.rename}</DialogTitle></DialogHeader>
        <form id="rename-form" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
          <Field label={t.files.name} htmlFor="f-name">
            <Input id="f-name" value={name} onChange={(e) => setName(e.target.value)} required autoFocus />
          </Field>
        </form>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
          <Button type="submit" form="rename-form" disabled={save.isPending}>{t.common.save}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function MoveDialog({ ids, onClose, onMoved }: { ids: number[]; onClose: () => void; onMoved: () => void }) {
  const t = useT()
  const queryClient = useQueryClient()
  const [target, setTarget] = useState('none')
  const move = useMutation({
    mutationFn: () => api.put<number>('/files/category', { ids, category_id: target === 'none' ? null : Number(target) }),
    onSuccess: (n) => {
      toast.success(fmt(t.fileCategories.moved, { count: n }))
      queryClient.invalidateQueries({ queryKey: ['files'] })
      queryClient.invalidateQueries({ queryKey: ['file-categories'] })
      onMoved()
      onClose()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-sm">
        <DialogHeader><DialogTitle>{fmt(t.fileCategories.moveTitle, { count: ids.length })}</DialogTitle></DialogHeader>
        <Field label={t.fileCategories.target} htmlFor="move-target">
          <CategorySelect id="move-target" value={target} onChange={setTarget} rootLabel={t.fileCategories.uncategorised} />
        </Field>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{t.common.cancel}</Button>
          <Button disabled={move.isPending} onClick={() => move.mutate()}>{t.fileCategories.move}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function Preview({ file, onClose }: { file: StoredFile; onClose: () => void }) {
  const t = useT()
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-3xl">
        <DialogHeader><DialogTitle className="truncate pr-8">{file.name}</DialogTitle></DialogHeader>
        <div className="grid max-h-[70vh] place-items-center overflow-hidden rounded-md bg-muted/40">
          {file.kind === 'image' && <img src={file.url} alt={file.name} className="max-h-[70vh] object-contain" />}
          {file.kind === 'video' && <video src={file.url} controls className="max-h-[70vh] w-full" />}
          {file.kind === 'audio' && <audio src={file.url} controls className="m-8 w-full max-w-md" />}
        </div>
        <p className="text-xs text-muted-foreground">
          {formatBytes(file.size)} · {file.mime} · {file.uploader ?? '–'} · {formatTime(file.created_at)}
        </p>
        <DialogFooter>
          <Button variant="outline" nativeButton={false} render={<a href={file.url} target="_blank" rel="noreferrer" />}><ExternalLink /> {t.files.open}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export default function FilesPage() {
  const t = useT()
  const can = usePermission()
  const queryClient = useQueryClient()
  const paging = usePaging(20)
  const [keyword, setKeyword] = useState('')
  const [kind, setKind] = useState('')
  const [category, setCategory] = useState<CategoryFilter>('')
  const [moving, setMoving] = useState(false)
  const [selected, setSelected] = useState<Set<number | string>>(new Set())
  const [renaming, setRenaming] = useState<StoredFile | null>(null)
  const [previewing, setPreviewing] = useState<StoredFile | null>(null)
  const [dragging, setDragging] = useState(false)
  const input = useRef<HTMLInputElement>(null)
  const { copied, copy } = useCopy()

  const query = useQuery({
    queryKey: ['files', paging.page, paging.pageSize, keyword, kind, category],
    queryFn: () => api.get<Page<StoredFile>>('/files', { page: paging.page, page_size: paging.pageSize, keyword, kind, category }),
    placeholderData: keepPreviousData,
  })
  const [percent, setPercent] = useState<number | null>(null)
  // Uploads land in the category on screen.
  const target = category === '' || category === 'none' ? null : Number(category)
  const upload = useMutation({
    mutationFn: async (files: File[]) => {
      const total = files.reduce((n, f) => n + f.size, 0) || 1
      let done = 0
      setPercent(0)
      const saved: StoredFile[] = []
      const small = files.filter((f) => f.size <= CHUNK_SIZE)
      if (small.length) {
        saved.push(...(await api.upload<StoredFile[]>(target === null ? '/files' : `/files?category_id=${target}`, small)))
        done += small.reduce((n, f) => n + f.size, 0)
        setPercent(Math.round((done / total) * 100))
      }
      for (const f of files.filter((f) => f.size > CHUNK_SIZE)) {
        saved.push(await uploadChunked<StoredFile>(f, (sent) => setPercent(Math.round(((done + sent) / total) * 100)), target))
        done += f.size
      }
      return saved
    },
    onSettled: () => setPercent(null),
    onSuccess: (saved) => {
      toast.success(fmt(t.files.uploaded, { count: saved.length }))
      paging.reset()
      queryClient.invalidateQueries({ queryKey: ['files'] })
      queryClient.invalidateQueries({ queryKey: ['file-categories'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const remove = useMutation({
    mutationFn: (ids: number[]) => api.del('/files', { ids }),
    onSuccess: () => {
      toast.success(t.common.deleted)
      setSelected(new Set())
      queryClient.invalidateQueries({ queryKey: ['files'] })
      queryClient.invalidateQueries({ queryKey: ['file-categories'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const canUpload = can('system:file:upload')
  const canSelect = can('system:file:delete') || can('system:file:edit')
  const send = (list: FileList | null) => {
    if (list?.length) upload.mutate([...list])
  }
  const open = (f: StoredFile) => (['image', 'video', 'audio'].includes(f.kind) ? setPreviewing(f) : window.open(f.url, '_blank', 'noreferrer'))

  const actions = (f: StoredFile, size: 'icon-xs' | 'icon-sm' = 'icon-sm') => (
    <>
      <Button variant="ghost" size={size} aria-label={t.files.copyLink} title={t.files.copyLink} onClick={() => copy(f)}>
        {copied === f.id ? <Check /> : <Copy />}
      </Button>
      {can('system:file:edit') && (
        <Button variant="ghost" size={size} aria-label={t.files.rename} title={t.files.rename} onClick={() => setRenaming(f)}><Pencil /></Button>
      )}
      {can('system:file:delete') && (
        <ConfirmButton title={fmt(t.files.deleteConfirm, { name: f.name })} description={t.common.cannotUndo} onConfirm={() => remove.mutate([f.id])} />
      )}
    </>
  )

  const columns: Column<StoredFile>[] = [
    {
      id: 'name',
      header: t.files.name,
      fixed: true,
      cell: (f) => (
        <button type="button" className="flex min-w-0 items-center gap-3 text-left" onClick={() => open(f)}>
          <div className="size-9 shrink-0 overflow-hidden rounded-md border [&_svg]:size-4 [&_span]:hidden"><Thumb file={f} /></div>
          <span className="truncate font-medium hover:underline">{f.name}</span>
        </button>
      ),
    },
    { id: 'kind', header: t.files.kind, cell: (f) => <span className="text-muted-foreground">{t.files.kinds[f.kind]} · <span className="font-mono text-xs uppercase">{f.ext}</span></span> },
    { id: 'size', header: t.files.size, className: 'text-right', cell: (f) => <span className="tabular-nums">{formatBytes(f.size)}</span> },
    { id: 'uploader', header: t.files.uploader, cell: (f) => f.uploader ?? '–' },
    { id: 'created', header: t.common.created, cell: (f) => <span className="text-muted-foreground">{formatTime(f.created_at)}</span> },
    { id: 'actions', header: t.common.actions, fixed: true, className: 'w-28 text-right', cell: (f) => <div className="flex justify-end">{actions(f)}</div> },
  ]

  return (
    <div
      className="relative"
      onDragOver={(e) => {
        if (!canUpload || !e.dataTransfer.types.includes('Files')) return
        e.preventDefault()
        setDragging(true)
      }}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setDragging(false)
      }}
      onDrop={(e) => {
        e.preventDefault()
        setDragging(false)
        if (canUpload) send(e.dataTransfer.files)
      }}
    >
      <PageHeader title={t.files.title} description={t.files.description} />
      <div className="grid items-start gap-6 lg:grid-cols-[15rem_minmax(0,1fr)]">
        <FileCategoryPanel
          value={category}
          onChange={(c) => { paging.reset(); setSelected(new Set()); setCategory(c) }}
          editable={can('system:file:edit')}
          className="lg:sticky lg:top-4"
        />
        <Card>
          <CardContent>
            <DataTable
              id="files"
              columns={columns}
              rows={query.data?.list}
              rowKey={(f) => f.id}
              loading={query.isFetching}
              onRefresh={() => query.refetch()}
              pagination={paging.props(query.data?.total ?? 0)}
              selection={canSelect ? { selected, onChange: setSelected } : undefined}
              filters={
                <>
                  <SearchInput value={keyword} onChange={(k) => { paging.reset(); setKeyword(k) }} placeholder={t.files.search} />
                  <FilterSelect
                    value={kind}
                    onChange={(k) => { paging.reset(); setKind(k) }}
                    allLabel={t.files.allKinds}
                    options={(['image', 'document', 'video', 'audio', 'archive'] as const).map((k) => ({ value: k, label: t.files.kinds[k] }))}
                  />
                </>
              }
              actions={
                canUpload && (
                  <>
                    <input ref={input} type="file" multiple hidden onChange={(e) => { send(e.target.files); e.target.value = '' }} />
                    <Button size="sm" disabled={upload.isPending} onClick={() => input.current?.click()}>
                      <Upload className={cn(upload.isPending && 'animate-bounce')} /> {upload.isPending ? `${t.files.uploading} ${percent ?? 0}%` : t.files.upload}
                    </Button>
                  </>
                )
              }
              batchActions={
                <>
                  {can('system:file:edit') && (
                    <Button variant="ghost" size="sm" onClick={() => setMoving(true)}><FolderInput /> {t.fileCategories.move}</Button>
                  )}
                  {can('system:file:delete') && (
                    <ConfirmButton
                      title={fmt(t.common.batchDeleteConfirm, { count: selected.size })}
                      description={t.common.cannotUndo}
                      onConfirm={() => remove.mutate([...selected] as number[])}
                      trigger={<Button variant="ghost" size="sm" className="text-destructive"><Trash2 /> {t.common.batchDelete}</Button>}
                    />
                  )}
                </>
              }
              grid={(f, { checked, toggle }) => (
                <div
                  className={cn(
                    'group relative overflow-hidden rounded-lg border bg-card transition hover:shadow-sm',
                    checked && 'border-primary ring-2 ring-primary/30',
                  )}
                >
                  <button type="button" className="block aspect-square w-full overflow-hidden border-b" onClick={() => open(f)} aria-label={f.name}>
                    <Thumb file={f} className="transition group-hover:scale-[1.03]" />
                  </button>
                  {canSelect && (
                    <Checkbox
                      checked={checked}
                      onCheckedChange={toggle}
                      aria-label={t.logs.selectRow}
                      className={cn('absolute top-2 left-2 bg-background/90 shadow-sm transition', !checked && 'opacity-0 group-hover:opacity-100 focus-visible:opacity-100')}
                    />
                  )}
                  <div className="grid gap-0.5 px-2.5 py-2">
                    <span className="truncate text-sm font-medium" title={f.name}>{f.name}</span>
                    <div className="flex items-center justify-between gap-1">
                      <span className="text-xs text-muted-foreground tabular-nums">{formatBytes(f.size)}</span>
                      <div className="-mr-1.5 flex opacity-0 transition group-hover:opacity-100 focus-within:opacity-100">{actions(f, 'icon-xs')}</div>
                    </div>
                  </div>
                </div>
              )}
            />
          </CardContent>
        </Card>
      </div>
      {dragging && (
        <div className="pointer-events-none absolute inset-0 z-20 grid place-items-center rounded-xl border-2 border-dashed border-primary bg-primary/5 backdrop-blur-[1px]">
          <div className="grid justify-items-center gap-2 text-primary">
            <Upload className="size-8" />
            <span className="font-medium">{t.files.dropHere}</span>
          </div>
        </div>
      )}
      {renaming && <RenameDialog file={renaming} onClose={() => setRenaming(null)} />}
      {previewing && <Preview file={previewing} onClose={() => setPreviewing(null)} />}
      {moving && <MoveDialog ids={[...selected] as number[]} onClose={() => setMoving(false)} onMoved={() => setSelected(new Set())} />}
    </div>
  )
}
