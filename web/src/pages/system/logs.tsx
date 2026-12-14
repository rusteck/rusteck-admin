import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Search, Trash2 } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { EmptyRow, MethodBadge, PageHeader, Pager } from '@/components/common'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Checkbox } from '@/components/ui/checkbox'
import { Input } from '@/components/ui/input'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { api } from '@/lib/api'
import { errorMessage, formatTime } from '@/lib/queries'
import type { OperationLog, Page } from '@/lib/types'

const PAGE_SIZE = 15

function StatusBadge({ status }: { status: number }) {
  const variant = status >= 500 ? 'destructive' : status >= 400 ? 'outline' : 'secondary'
  return <Badge variant={variant} className="font-mono">{status}</Badge>
}

export default function LogsPage() {
  const queryClient = useQueryClient()
  const [page, setPage] = useState(1)
  const [keyword, setKeyword] = useState('')
  const [search, setSearch] = useState('')
  const [selected, setSelected] = useState<Set<number>>(new Set())

  const { data, isLoading } = useQuery({
    queryKey: ['logs', page, search],
    queryFn: () => api.get<Page<OperationLog>>('/operation-logs', { page, page_size: PAGE_SIZE, keyword: search }),
    placeholderData: keepPreviousData,
  })
  const remove = useMutation({
    mutationFn: () => api.del<number>('/operation-logs', { ids: [...selected] }),
    onSuccess: (n) => {
      toast.success(`Deleted ${n} log(s)`)
      setSelected(new Set())
      queryClient.invalidateQueries({ queryKey: ['logs'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  const ids = data?.list.map((l) => l.id) ?? []
  const allSelected = ids.length > 0 && ids.every((id) => selected.has(id))
  const toggle = (list: number[], on: boolean) =>
    setSelected((s) => {
      const next = new Set(s)
      for (const id of list) {
        if (on) next.add(id)
        else next.delete(id)
      }
      return next
    })

  return (
    <>
      <PageHeader title="Operation logs" description="Every write request: who, what, result and how long it took.">
        <form className="relative" onSubmit={(e) => { e.preventDefault(); setPage(1); setSearch(keyword) }}>
          <Search className="absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
          <Input className="w-56 pl-8" placeholder="Search user or path" value={keyword} onChange={(e) => setKeyword(e.target.value)} />
        </form>
        <Button variant="destructive" disabled={selected.size === 0 || remove.isPending} onClick={() => remove.mutate()}>
          <Trash2 /> Delete selected ({selected.size})
        </Button>
      </PageHeader>
      <Card>
        <CardContent>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead className="w-10">
                  <Checkbox checked={allSelected} onCheckedChange={(on) => toggle(ids, on)} aria-label="Select page" />
                </TableHead>
                <TableHead>User</TableHead>
                <TableHead className="w-24">Method</TableHead>
                <TableHead>Path</TableHead>
                <TableHead>Status</TableHead>
                <TableHead>Latency</TableHead>
                <TableHead>IP</TableHead>
                <TableHead>Time</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {!data?.list.length && <EmptyRow cols={8} loading={isLoading} />}
              {data?.list.map((l) => (
                <TableRow key={l.id}>
                  <TableCell>
                    <Checkbox checked={selected.has(l.id)} onCheckedChange={(on) => toggle([l.id], on)} aria-label="Select row" />
                  </TableCell>
                  <TableCell className="font-medium">{l.username ?? '–'}</TableCell>
                  <TableCell><MethodBadge method={l.method} /></TableCell>
                  <TableCell><code className="font-mono text-xs">{l.path}</code></TableCell>
                  <TableCell><StatusBadge status={l.status} /></TableCell>
                  <TableCell className="tabular-nums">{l.latency_ms} ms</TableCell>
                  <TableCell className="text-muted-foreground">{l.ip ?? '–'}</TableCell>
                  <TableCell className="text-muted-foreground">{formatTime(l.created_at)}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
          {data && <Pager page={page} pageSize={PAGE_SIZE} total={data.total} onChange={setPage} />}
        </CardContent>
      </Card>
    </>
  )
}
