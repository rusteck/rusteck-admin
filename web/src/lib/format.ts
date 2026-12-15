/** `1536` → `1.5 KB`. */
export function formatBytes(bytes: number) {
  if (bytes < 1024) return `${bytes} B`
  const units = ['KB', 'MB', 'GB', 'TB']
  let value = bytes / 1024
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit++
  }
  return `${value.toFixed(value < 10 ? 1 : 0)} ${units[unit]}`
}

/** A time in the browser's own format, as wide as a real one: for placeholders. */
export const SAMPLE_TIME = new Date(2000, 0, 1, 23, 59, 59).toLocaleTimeString()
