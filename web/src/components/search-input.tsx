import { Search, X } from 'lucide-react'
import { useEffect, useState } from 'react'
import { Input } from '@/components/ui/input'
import { cn } from '@/lib/utils'

/** Search box that reports its value after typing pauses (or on Enter). */
export function SearchInput({
  value, onChange, placeholder, className,
}: { value: string; onChange: (v: string) => void; placeholder?: string; className?: string }) {
  const [draft, setDraft] = useState(value)
  useEffect(() => {
    if (draft === value) return
    const id = setTimeout(() => onChange(draft.trim()), 350)
    return () => clearTimeout(id)
  }, [draft, value, onChange])
  return (
    <div className={cn('relative w-full sm:w-64', className)}>
      <Search className="absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
      <Input
        className="pr-8 pl-8"
        placeholder={placeholder}
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        onKeyDown={(e) => e.key === 'Enter' && onChange(draft.trim())}
      />
      {draft && (
        <button
          type="button"
          className="absolute top-1/2 right-2 -translate-y-1/2 rounded-sm p-0.5 text-muted-foreground hover:text-foreground"
          onClick={() => { setDraft(''); onChange('') }}
          aria-label="clear"
        >
          <X className="size-3.5" />
        </button>
      )}
    </div>
  )
}

