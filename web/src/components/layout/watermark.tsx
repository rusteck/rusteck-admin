import { useMemo } from 'react'
import { useMe } from '@/lib/queries'
import { useSettings } from '@/stores/settings'

/** Tiled text over the whole page (Settings → Watermark), e.g. to trace screenshots. Clicks pass through. */
export function Watermark() {
  const { watermark, watermarkText } = useSettings()
  const { data: me } = useMe()
  const text = watermarkText.trim() || (me ? me.nickname || me.username : '')
  const image = useMemo(() => {
    const escaped = text.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`)
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="280" height="180"><text x="50%" y="50%" fill="#888" fill-opacity="0.16" font-family="sans-serif" font-size="15" text-anchor="middle" dominant-baseline="middle" transform="rotate(-22 140 90)">${escaped}</text></svg>`
    return `url("data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}")`
  }, [text])
  if (!watermark || !text) return null
  return <div aria-hidden className="pointer-events-none fixed inset-0 z-[100] select-none print:block" style={{ backgroundImage: image }} />
}
