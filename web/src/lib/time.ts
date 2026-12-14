/** `YYYY-MM-DD` (local) → RFC 3339 at local midnight, optionally a day later. */
export function dayBound(date: string, nextDay = false) {
  if (!date) return undefined
  const d = new Date(`${date}T00:00:00`)
  if (nextDay) d.setDate(d.getDate() + 1)
  return d.toISOString()
}
