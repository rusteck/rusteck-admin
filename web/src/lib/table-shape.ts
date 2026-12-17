/**
 * How a DataTable looked last time, so its loading placeholder takes the same space: row height
 * and count, pagination, and the sizes of the toolbar's items (filters on the left, buttons on the
 * right), which the placeholder lays out the same way so it wraps at the same widths. The table
 * measures itself after it renders; the defaults below were measured on the seeded pages at 1440 px.
 */
export type Size = [width: number, height: number]

export interface TableShape {
  rows: number
  rowHeight: number
  pagination: boolean
  bar: { left: Size[]; right: Size[] }
}

const DEFAULTS: Record<string, TableShape> = {
  users: { rows: 7, rowHeight: 58.5, pagination: true, bar: { left: [[256, 32], [144, 32], [1, 1], [144, 32], [1, 1]], right: [[66, 28], [66, 28], [92, 28], [28, 28], [28, 28]] } },
  roles: { rows: 2, rowHeight: 53, pagination: false, bar: { left: [], right: [[92, 28], [28, 28], [28, 28]] } },
  apis: { rows: 20, rowHeight: 53, pagination: true, bar: { left: [[256, 32], [128, 32], [1, 1], [160, 32], [1, 1]], right: [[66, 28], [90, 28], [28, 28], [28, 28]] } },
  logs: { rows: 20, rowHeight: 46, pagination: true, bar: { left: [[256, 32], [128, 32], [1, 1], [128, 32], [1, 1], [304, 32]], right: [[66, 28], [28, 28], [28, 28]] } },
  'login-logs': { rows: 20, rowHeight: 46, pagination: true, bar: { left: [[256, 32], [128, 32], [1, 1], [304, 32]], right: [[66, 28], [28, 28], [28, 28]] } },
  params: { rows: 4, rowHeight: 57, pagination: true, bar: { left: [[256, 32]], right: [[92, 28], [28, 28], [28, 28]] } },
  jobs: { rows: 4, rowHeight: 58.5, pagination: false, bar: { left: [[256, 32]], right: [[92, 28], [28, 28], [28, 28]] } },
  'dict-items': { rows: 3, rowHeight: 53, pagination: false, bar: { left: [], right: [[105, 28], [28, 28], [28, 28]] } },
  notices: { rows: 1, rowHeight: 58, pagination: false, bar: { left: [], right: [[92, 28], [28, 28], [28, 28]] } },
  menus: { rows: 21, rowHeight: 45, pagination: false, bar: { left: [[88, 28], [88, 28]], right: [[92, 28], [28, 28]] } },
  // The media library opens as a tile grid: the placeholder draws tiles instead of rows.
  files: { rows: 0, rowHeight: 0, pagination: true, bar: { left: [[256, 32], [144, 32], [1, 1]], right: [[66, 28], [54, 30], [28, 28], [28, 28]] } },
}
const FALLBACK: TableShape = { rows: 5, rowHeight: 53, pagination: true, bar: { left: [[256, 32]], right: [[92, 28], [28, 28], [28, 28]] } }
const KEY = 'rusteck-table-shapes'

function read(): Record<string, TableShape> {
  try {
    return JSON.parse(sessionStorage.getItem(KEY) ?? '{}') as Record<string, TableShape>
  } catch {
    return {}
  }
}

export function tableShape(id: string | undefined): TableShape {
  if (!id) return FALLBACK
  const saved = read()[id]
  return saved?.bar ? saved : DEFAULTS[id] ?? FALLBACK
}

export function rememberTableShape(id: string, shape: TableShape) {
  const all = read()
  if (JSON.stringify(all[id]) === JSON.stringify(shape)) return
  all[id] = shape
  sessionStorage.setItem(KEY, JSON.stringify(all))
}

/** Sizes of an element's visible children (hidden inputs report 0×0 and take no gap). */
export function childSizes(el: Element | null | undefined): Size[] {
  if (!el) return []
  return [...el.children].flatMap((c) => {
    const b = c.getBoundingClientRect()
    return b.width || b.height ? [[Math.round(b.width), Math.round(b.height)] as Size] : []
  })
}

/** Page component → the id of its main DataTable. */
export const PAGE_TABLES: Record<string, string> = {
  'system/users': 'users',
  'system/departments': 'departments',
  'system/positions': 'positions',
  'system/roles': 'roles',
  'system/apis': 'apis',
  'system/logs': 'logs',
  'system/login-logs': 'login-logs',
  'system/params': 'params',
  'system/jobs': 'jobs',
  'system/menus': 'menus',
  'system/api-tokens': 'api-tokens',
  'system/error-logs': 'error-logs',
  'system/export-templates': 'export-templates',
  'plugins/notice/index': 'notices',
}
