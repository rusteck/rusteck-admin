import { useIsFetching, useIsMutating } from '@tanstack/react-query'

/** A thin animated bar under the header while any request is in flight. */
export function ProgressBar() {
  const busy = useIsFetching() + useIsMutating() > 0
  return (
    <div className="pointer-events-none absolute inset-x-0 bottom-0 h-0.5 overflow-hidden" aria-hidden>
      {busy && <div className="h-full w-2/5 bg-primary" style={{ animation: 'rusteck-progress 1s ease-in-out infinite' }} />}
    </div>
  )
}
