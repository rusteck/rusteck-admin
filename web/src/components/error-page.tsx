import { isRouteErrorResponse, Link, useRouteError } from 'react-router'
import { Button } from '@/components/ui/button'
import { useT } from '@/i18n'

/** Shown instead of a blank screen when a page throws. */
export function ErrorPage() {
  const t = useT()
  const error = useRouteError()
  const message = isRouteErrorResponse(error)
    ? `${error.status} ${error.statusText}`
    : error instanceof Error
      ? error.message
      : String(error)
  return (
    <div className="flex min-h-[60svh] flex-col items-center justify-center gap-3 p-6 text-center">
      <p className="bg-gradient-to-b from-foreground to-foreground/30 bg-clip-text text-7xl font-bold tracking-tighter text-transparent">
        Oops
      </p>
      <p className="text-lg font-semibold">{t.layout.errorTitle}</p>
      <pre className="max-w-xl overflow-x-auto rounded-md bg-muted px-3 py-2 text-left text-xs text-muted-foreground">{message}</pre>
      <div className="mt-2 flex gap-2">
        <Button variant="outline" onClick={() => location.reload()}>{t.common.refresh}</Button>
        <Button render={<Link to="/" />}>{t.layout.backHome}</Button>
      </div>
    </div>
  )
}
