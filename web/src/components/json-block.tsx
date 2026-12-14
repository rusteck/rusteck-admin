import { Check, Copy } from 'lucide-react'
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { useT } from '@/i18n'

function pretty(text: string) {
  try {
    return JSON.stringify(JSON.parse(text), null, 2)
  } catch {
    return text
  }
}

/** Pretty-printed JSON (or plain text) with a copy button. */
export function JsonBlock({ label, text }: { label: string; text?: string | null }) {
  const t = useT()
  const [copied, setCopied] = useState(false)
  if (!text) return null
  const body = pretty(text)
  return (
    <div className="grid gap-1.5">
      <div className="flex items-center justify-between">
        <span className="text-sm text-muted-foreground">{label}</span>
        <Button
          variant="ghost"
          size="icon-xs"
          aria-label={t.common.copy}
          title={copied ? t.common.copied : t.common.copy}
          onClick={() => {
            navigator.clipboard.writeText(body)
            setCopied(true)
            setTimeout(() => setCopied(false), 1500)
          }}
        >
          {copied ? <Check /> : <Copy />}
        </Button>
      </div>
      <pre className="max-h-72 overflow-auto rounded-md border bg-muted/40 p-3 font-mono text-xs leading-relaxed whitespace-pre-wrap break-all">{body}</pre>
    </div>
  )
}
