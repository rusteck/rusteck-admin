import { ChevronLeft, ChevronRight, Trash2 } from 'lucide-react'
import { useState } from 'react'
import {
  AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter,
  AlertDialogHeader, AlertDialogTitle, AlertDialogTrigger,
} from '@/components/ui/alert-dialog'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Label } from '@/components/ui/label'
import { TableCell, TableRow } from '@/components/ui/table'
import { fmt, useT } from '@/i18n'

export function PageHeader({ title, description, children }: { title: string; description?: React.ReactNode; children?: React.ReactNode }) {
  return (
    <div className="mb-4 flex flex-wrap items-end justify-between gap-3">
      <div>
        <h1 className="text-xl font-semibold tracking-tight">{title}</h1>
        {description && <p className="text-sm text-muted-foreground">{description}</p>}
      </div>
      <div className="flex flex-wrap items-center gap-2">{children}</div>
    </div>
  )
}

export function ConfirmButton({
  title, description, onConfirm, children, disabled, trigger, extra,
}: {
  title: string
  description?: string
  onConfirm: () => void
  children?: React.ReactNode
  disabled?: boolean
  /** Replaces the default trash icon button. */
  trigger?: React.ReactElement
  /** Options shown above the buttons. */
  extra?: React.ReactNode
}) {
  const t = useT()
  const [open, setOpen] = useState(false)
  return (
    <AlertDialog open={open} onOpenChange={setOpen}>
      {trigger ? (
        <AlertDialogTrigger render={trigger} disabled={disabled} />
      ) : (
        <AlertDialogTrigger
          render={<Button variant="ghost" size="icon-sm" aria-label={title} title={title} disabled={disabled} className="text-destructive" />}
        >
          {children ?? <Trash2 />}
        </AlertDialogTrigger>
      )}
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>{title}</AlertDialogTitle>
          {description && <AlertDialogDescription>{description}</AlertDialogDescription>}
        </AlertDialogHeader>
        {extra}
        <AlertDialogFooter>
          <AlertDialogCancel>{t.common.cancel}</AlertDialogCancel>
          <AlertDialogAction
            variant="destructive"
            onClick={() => {
              setOpen(false)
              onConfirm()
            }}
          >
            {t.common.confirm}
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  )
}

export function Pager({ page, pageSize, total, onChange }: { page: number; pageSize: number; total: number; onChange: (page: number) => void }) {
  const t = useT()
  const pages = Math.max(1, Math.ceil(total / pageSize))
  return (
    <div className="flex items-center justify-end gap-2 pt-3 text-sm text-muted-foreground">
      <span>{fmt(t.common.total, { total, page, pages })}</span>
      <Button variant="outline" size="icon-sm" disabled={page <= 1} onClick={() => onChange(page - 1)} aria-label={t.common.prevPage}>
        <ChevronLeft />
      </Button>
      <Button variant="outline" size="icon-sm" disabled={page >= pages} onClick={() => onChange(page + 1)} aria-label={t.common.nextPage}>
        <ChevronRight />
      </Button>
    </div>
  )
}

export function EmptyRow({ cols, loading }: { cols: number; loading?: boolean }) {
  const t = useT()
  return (
    <TableRow>
      <TableCell colSpan={cols} className="h-24 text-center text-muted-foreground">
        {loading ? t.common.loading : t.common.noData}
      </TableCell>
    </TableRow>
  )
}

const METHOD_STYLE: Record<string, string> = {
  GET: 'bg-sky-500/15 text-sky-700 dark:text-sky-300',
  POST: 'bg-emerald-500/15 text-emerald-700 dark:text-emerald-300',
  PUT: 'bg-amber-500/15 text-amber-700 dark:text-amber-300',
  PATCH: 'bg-violet-500/15 text-violet-700 dark:text-violet-300',
  DELETE: 'bg-rose-500/15 text-rose-700 dark:text-rose-300',
}

export function MethodBadge({ method }: { method: string }) {
  return (
    <Badge variant="secondary" className={`font-mono ${METHOD_STYLE[method] ?? ''}`}>
      {method}
    </Badge>
  )
}

/** Label + control, stacked. */
export function Field({ label, htmlFor, hint, children }: { label: string; htmlFor?: string; hint?: string; children: React.ReactNode }) {
  return (
    <div className="grid gap-2">
      <Label htmlFor={htmlFor}>{label}</Label>
      {children}
      {hint && <p className="text-xs text-muted-foreground">{hint}</p>}
    </div>
  )
}

/** Local form state with a single field setter. */
export function useForm<T extends object>(initial: T) {
  const [value, setValue] = useState(initial)
  const set = <K extends keyof T>(key: K, v: T[K]) => setValue((prev) => ({ ...prev, [key]: v }))
  return { value, set, reset: setValue }
}
