import { ChevronLeft, ChevronRight, ChevronsLeft, ChevronsRight, Columns3, LayoutGrid, List, Rows3, RotateCw, X } from 'lucide-react'
import { useLayoutEffect, useRef, useState } from 'react'
import { create } from 'zustand'
import { persist } from 'zustand/middleware'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import {
  DropdownMenu, DropdownMenuCheckboxItem, DropdownMenuContent, DropdownMenuGroup, DropdownMenuLabel,
  DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuSeparator, DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Skeleton } from '@/components/ui/skeleton'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { fmt, useT } from '@/i18n'
import { childSizes, rememberTableShape, tableShape } from '@/lib/table-shape'
import { cn } from '@/lib/utils'

export interface Column<T> {
  id: string
  header: React.ReactNode
  cell: (row: T) => React.ReactNode
  className?: string
  /** Hidden until the user turns it on under Columns. */
  defaultHidden?: boolean
  /** Always shown (no toggle under Columns). */
  fixed?: boolean
}

type Density = 'compact' | 'comfortable'
type View = 'table' | 'grid'

/** Per-table view preferences (hidden columns, density), remembered in this browser. */
const useTablePrefs = create<{
  prefs: Record<string, { hidden?: string[]; density?: Density; view?: View }>
  set: (table: string, patch: { hidden?: string[]; density?: Density; view?: View }) => void
}>()(
  persist(
    (set) => ({
      prefs: {},
      set: (table, patch) => set((s) => ({ prefs: { ...s.prefs, [table]: { ...s.prefs[table], ...patch } } })),
    }),
    { name: 'rusteck-table-prefs' },
  ),
)

export const PAGE_SIZES = [10, 20, 50, 100]

export interface Pagination {
  page: number
  pageSize: number
  total: number
  onPageChange: (page: number) => void
  onPageSizeChange: (size: number) => void
}

export interface DataTableProps<T> {
  /** Key for remembering column and density preferences. */
  id: string
  columns: Column<T>[]
  rows: T[] | undefined
  rowKey: (row: T) => number | string
  loading?: boolean
  /** Filters and search, left of the toolbar. */
  filters?: React.ReactNode
  /** Buttons such as "New", right of the toolbar. */
  actions?: React.ReactNode
  onRefresh?: () => void
  /** Enables row checkboxes; the bar shows `batchActions` while rows are selected. */
  selection?: { selected: Set<number | string>; onChange: (next: Set<number | string>) => void; disabled?: (row: T) => boolean }
  batchActions?: React.ReactNode
  pagination?: Pagination
  onRowClick?: (row: T) => void
  /** Offers a card grid besides the table; `toggle` selects the card. */
  grid?: (row: T, ctx: { checked: boolean; toggle: (on: boolean) => void }) => React.ReactNode
}

export function DataTable<T>({
  id, columns, rows, rowKey, loading, filters, actions, onRefresh, selection, batchActions, pagination, onRowClick, grid,
}: DataTableProps<T>) {
  const t = useT()
  const prefs = useTablePrefs((s) => s.prefs[id])
  const setPrefs = useTablePrefs((s) => s.set)
  const hidden = new Set(prefs?.hidden ?? columns.filter((c) => c.defaultHidden).map((c) => c.id))
  const density = prefs?.density ?? 'comfortable'
  const view: View = grid ? (prefs?.view ?? 'grid') : 'table'
  const shown = columns.filter((c) => !hidden.has(c.id))

  const selectable = (rows ?? []).filter((r) => !selection?.disabled?.(r))
  const pageKeys = selectable.map(rowKey)
  const allSelected = !!selection && pageKeys.length > 0 && pageKeys.every((k) => selection.selected.has(k))
  const someSelected = !!selection && pageKeys.some((k) => selection.selected.has(k))
  const toggle = (keys: (number | string)[], on: boolean) => {
    if (!selection) return
    const next = new Set(selection.selected)
    for (const k of keys) {
      if (on) next.add(k)
      else next.delete(k)
    }
    selection.onChange(next)
  }
  const colSpan = shown.length + (selection ? 1 : 0)
  const shape = tableShape(id)
  const root = useRef<HTMLDivElement>(null)
  // Remember how the loaded table looks so the next placeholder takes the same space.
  const count = rows?.length ?? 0
  useLayoutEffect(() => {
    if (loading || !count || !id || !root.current || selection?.selected.size) return
    const bar = root.current.querySelector('[data-table-toolbar]')
    if (!bar?.lastElementChild) return
    const left = childSizes(bar).slice(0, -1)
    const right = childSizes(bar.lastElementChild)
    const tiles = grid && view === 'grid'
    const row = root.current.querySelector('tbody tr')
    if (!tiles && !row) return
    const rowHeight = row ? Math.round(row.getBoundingClientRect().height * 2) / 2 : 0
    rememberTableShape(id, { rows: tiles ? 0 : count, rowHeight, pagination: !!pagination, bar: { left, right } })
  })
  const cellPad = density === 'compact' ? 'py-1.5' : 'py-3'

  return (
    <div className="grid gap-3" ref={root}>
      <div className="flex flex-wrap items-center gap-2" data-table-toolbar>
        {selection && selection.selected.size > 0 ? (
          <div className="flex h-8 items-center gap-2 rounded-md bg-primary/10 px-3 text-sm animate-in fade-in-0">
            <span className="font-medium">{fmt(t.common.selected, { count: selection.selected.size })}</span>
            <Button variant="ghost" size="icon-xs" aria-label={t.common.clearSelection} onClick={() => selection.onChange(new Set())}>
              <X />
            </Button>
            <div className="flex items-center gap-1">{batchActions}</div>
          </div>
        ) : (
          filters
        )}
        <div className="ml-auto flex items-center gap-1">
          {actions}
          {grid && (
            <div className="flex rounded-md border p-0.5">
              {(['grid', 'table'] as const).map((v) => {
                const Icon = v === 'grid' ? LayoutGrid : List
                const label = v === 'grid' ? t.common.gridView : t.common.listView
                return (
                  <Button
                    key={v}
                    variant={view === v ? 'secondary' : 'ghost'}
                    size="icon-xs"
                    aria-label={label}
                    title={label}
                    aria-pressed={view === v}
                    onClick={() => setPrefs(id, { view: v })}
                  >
                    <Icon />
                  </Button>
                )
              })}
            </div>
          )}
          {onRefresh && (
            <Button variant="ghost" size="icon-sm" onClick={onRefresh} aria-label={t.common.refresh} title={t.common.refresh}>
              <RotateCw className={cn(loading && 'animate-spin')} />
            </Button>
          )}
          <DropdownMenu>
            <DropdownMenuTrigger render={<Button variant="ghost" size="icon-sm" aria-label={t.common.columns} title={t.common.columns} />}>
              <Columns3 />
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="min-w-44">
              <DropdownMenuGroup>
                <DropdownMenuLabel>{t.common.columns}</DropdownMenuLabel>
                {columns.filter((c) => !c.fixed).map((c) => (
                  <DropdownMenuCheckboxItem
                    key={c.id}
                    checked={!hidden.has(c.id)}
                    onCheckedChange={(on) => {
                      const next = new Set(hidden)
                      if (on) next.delete(c.id)
                      else next.add(c.id)
                      setPrefs(id, { hidden: [...next] })
                    }}
                  >
                    {c.header}
                  </DropdownMenuCheckboxItem>
                ))}
              </DropdownMenuGroup>
              <DropdownMenuSeparator />
              <DropdownMenuGroup>
                <DropdownMenuLabel>{t.common.density}</DropdownMenuLabel>
                <DropdownMenuRadioGroup value={density} onValueChange={(v) => setPrefs(id, { density: v as Density })}>
                  <DropdownMenuRadioItem value="comfortable"><Rows3 /> {t.common.comfortable}</DropdownMenuRadioItem>
                  <DropdownMenuRadioItem value="compact"><Rows3 /> {t.common.compact}</DropdownMenuRadioItem>
                </DropdownMenuRadioGroup>
              </DropdownMenuGroup>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </div>

      {view === 'grid' && grid ? (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(10rem,1fr))] gap-3">
          {loading && !rows?.length && Array.from({ length: 8 }, (_, i) => <Skeleton key={i} className="aspect-[4/5] rounded-lg" />)}
          {!loading && !rows?.length && (
            <div className="col-span-full grid h-40 place-items-center rounded-lg border border-dashed text-sm text-muted-foreground">{t.common.noData}</div>
          )}
          {rows?.map((row) => {
            const key = rowKey(row)
            return <div key={key} className="reveal">{grid(row, { checked: selection?.selected.has(key) ?? false, toggle: (on) => toggle([key], on) })}</div>
          })}
        </div>
      ) : (
      <div className="overflow-hidden rounded-lg border">
        <Table>
          <TableHeader className="bg-muted/50">
            <TableRow>
              {selection && (
                <TableHead className="w-10">
                  <Checkbox
                    checked={allSelected}
                    indeterminate={someSelected && !allSelected}
                    onCheckedChange={(on) => toggle(pageKeys, on)}
                    aria-label={t.logs.selectPage}
                  />
                </TableHead>
              )}
              {shown.map((c) => (
                <TableHead key={c.id} className={c.className}>{c.header}</TableHead>
              ))}
            </TableRow>
          </TableHeader>
          <TableBody>
            {loading && !rows?.length &&
              Array.from({ length: shape.rows }, (_, i) => (
                <TableRow key={i} style={{ height: shape.rowHeight }}>
                  {selection && <TableCell><Skeleton className="size-4" /></TableCell>}
                  {shown.map((c, j) => (
                    <TableCell key={c.id}><Skeleton className="h-4" style={{ width: `${[70, 55, 80, 45, 60][(i + j) % 5]}%` }} /></TableCell>
                  ))}
                </TableRow>
              ))}
            {!loading && !rows?.length && (
              <TableRow>
                <TableCell colSpan={colSpan} className="h-32 text-center text-muted-foreground">{t.common.noData}</TableCell>
              </TableRow>
            )}
            {rows?.map((row) => {
              const key = rowKey(row)
              const checked = selection?.selected.has(key) ?? false
              return (
                <TableRow
                  key={key}
                  data-state={checked ? 'selected' : undefined}
                  className={cn('reveal', onRowClick && 'cursor-pointer')}
                  onClick={onRowClick ? () => onRowClick(row) : undefined}
                >
                  {selection && (
                    <TableCell className={cellPad} onClick={(e) => e.stopPropagation()}>
                      <Checkbox
                        checked={checked}
                        disabled={selection.disabled?.(row)}
                        onCheckedChange={(on) => toggle([key], on)}
                        aria-label={t.logs.selectRow}
                      />
                    </TableCell>
                  )}
                  {shown.map((c) => (
                    <TableCell key={c.id} className={cn(cellPad, c.className)}>{c.cell(row)}</TableCell>
                  ))}
                </TableRow>
              )
            })}
          </TableBody>
        </Table>
      </div>
      )}

      {pagination && <TablePagination {...pagination} />}
    </div>
  )
}

function TablePagination({ page, pageSize, total, onPageChange, onPageSizeChange }: Pagination) {
  const t = useT()
  const pages = Math.max(1, Math.ceil(total / pageSize))
  const sizes = PAGE_SIZES.map((s) => ({ value: String(s), label: fmt(t.common.perPage, { size: s }) }))
  const nav = (label: string, to: number, disabled: boolean, Icon: typeof ChevronLeft) => (
    <Button variant="outline" size="icon-sm" disabled={disabled} onClick={() => onPageChange(to)} aria-label={label} title={label}>
      <Icon />
    </Button>
  )
  return (
    <div className="flex flex-wrap items-center justify-end gap-2 text-sm text-muted-foreground">
      <span className="mr-auto">{fmt(t.common.total, { total, page, pages })}</span>
      <Select items={sizes} value={String(pageSize)} onValueChange={(v) => v && onPageSizeChange(Number(v))}>
        <SelectTrigger size="sm" className="w-28"><SelectValue /></SelectTrigger>
        <SelectContent>
          {sizes.map((s) => <SelectItem key={s.value} value={s.value}>{s.label}</SelectItem>)}
        </SelectContent>
      </Select>
      {nav(t.common.firstPage, 1, page <= 1, ChevronsLeft)}
      {nav(t.common.prevPage, page - 1, page <= 1, ChevronLeft)}
      <span className="min-w-16 text-center tabular-nums text-foreground">{page} / {pages}</span>
      {nav(t.common.nextPage, page + 1, page >= pages, ChevronRight)}
      {nav(t.common.lastPage, pages, page >= pages, ChevronsRight)}
    </div>
  )
}

/** Page + page size state for a server-paginated table; changing filters should call `reset`. */
export function usePaging(initialSize = 10) {
  const [page, setPage] = useState(1)
  const [pageSize, setPageSize] = useState(initialSize)
  return {
    page,
    pageSize,
    reset: () => setPage(1),
    props: (total: number): Pagination => ({
      page,
      pageSize,
      total,
      onPageChange: setPage,
      onPageSizeChange: (s) => {
        setPageSize(s)
        setPage(1)
      },
    }),
  }
}
