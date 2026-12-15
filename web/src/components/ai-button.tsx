import { useMutation, useQuery } from '@tanstack/react-query'
import { Sparkles } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Textarea } from '@/components/ui/textarea'
import { useT } from '@/i18n'
import { api } from '@/lib/api'
import { errorMessage } from '@/lib/queries'

interface AiStatus { enabled: boolean; provider: string | null; model: string | null }

export function useAiStatus() {
  return useQuery({ queryKey: ['ai-status'], queryFn: () => api.get<AiStatus>('/ai/status'), staleTime: 5 * 60_000 }).data
}

/**
 * "Generate with AI": asks for a description, posts it to `endpoint` and hands back the draft.
 * Hidden when no model is configured.
 */
export function AiButton<T>({ endpoint, title, hint, placeholder, onDraft, size = 'default' }: {
  endpoint: string
  title: string
  hint: string
  placeholder: string
  onDraft: (draft: T) => void
  size?: 'default' | 'sm'
}) {
  const t = useT()
  const status = useAiStatus()
  const [open, setOpen] = useState(false)
  const [prompt, setPrompt] = useState('')
  const run = useMutation({
    mutationFn: () => api.post<T>(endpoint, { prompt }),
    onSuccess: (draft) => {
      onDraft(draft)
      setOpen(false)
      toast.success(t.ai.drafted)
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  if (!status?.enabled) return null
  return (
    <>
      <Button variant="outline" size={size} onClick={() => setOpen(true)}><Sparkles /> {t.ai.generate}</Button>
      <Dialog open={open} onOpenChange={(o) => !run.isPending && setOpen(o)}>
        <DialogContent className="sm:max-w-lg">
          <DialogHeader>
            <DialogTitle>{title}</DialogTitle>
            <DialogDescription>{hint}</DialogDescription>
          </DialogHeader>
          <Textarea
            autoFocus
            rows={5}
            value={prompt}
            maxLength={4000}
            placeholder={placeholder}
            onChange={(e) => setPrompt(e.target.value)}
            onKeyDown={(e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && prompt.trim()) run.mutate() }}
          />
          <p className="text-xs text-muted-foreground">{status.model}</p>
          <DialogFooter>
            <Button variant="outline" disabled={run.isPending} onClick={() => setOpen(false)}>{t.common.cancel}</Button>
            <Button disabled={run.isPending || !prompt.trim()} onClick={() => run.mutate()}>
              <Sparkles className={run.isPending ? 'animate-pulse' : undefined} /> {run.isPending ? t.ai.working : t.ai.generate}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  )
}
