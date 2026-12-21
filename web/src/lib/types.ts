export interface Page<T> {
  list: T[]
  total: number
  page: number
  page_size: number
}

export interface RoleBrief {
  id: number
  name: string
  code: string
  home_path: string
}

export interface Me {
  id: number
  username: string
  nickname: string
  email: string | null
  phone: string | null
  avatar: string | null
  /** Every role the user holds. */
  roles: RoleBrief[]
  /** The role the user acts as; null acts with all roles. */
  active_role_id: number | null
  /** Page to open after sign-in. */
  home: string
  is_admin: boolean
  /** 0 for the platform. */
  tenant_id: number
  tenant_name: string | null
  /** Button codes granted to this user (admins get all). */
  permissions: string[]
}

export interface MenuNode {
  id: number
  parent_id: number
  title: string
  path: string
  component: string | null
  icon: string | null
  sort: number
  hidden: boolean
  /** Set on buttons only. */
  permission: string | null
  /** Keep the page mounted while its tab is open. */
  keep_alive: boolean
  /** External URL or same-origin path opened instead of a page. */
  link: string | null
  /** With `link`: shown in a frame inside the app. */
  embed: boolean
  /** Query string added when the page is opened. */
  query: string | null
  children: MenuNode[]
}

export interface User {
  id: number
  username: string
  nickname: string
  email: string | null
  phone: string | null
  avatar: string | null
  enabled: boolean
  roles: RoleBrief[]
  tenant_id: number
  dept_id: number | null
  position_id: number | null
  created_at: string
}

export type DataScope = 'all' | 'roles' | 'self' | 'dept' | 'dept_and_below'

export interface Role {
  id: number
  name: string
  code: string
  description: string | null
  data_scope: DataScope
  home_path: string
  user_count: number
  tenant_id: number
  created_at: string
}

export interface Api {
  id: number
  path: string
  method: string
  api_group: string
  description: string
  created_at: string
}

export interface OperationLog {
  id: number
  user_id: number | null
  username: string | null
  method: string
  path: string
  status: number
  latency_ms: number
  ip: string | null
  user_agent: string | null
  created_at: string
  request_body?: string | null
  response_body?: string | null
}

export interface Stats {
  users: number
  roles: number
  menus: number
  apis: number
  operation_logs: number
}

export interface DayCount {
  date: string
  success: number
  error: number
}

export interface Activity {
  days: DayCount[]
  recent: OperationLog[]
}
export interface ServerInfo {
  host: {
    hostname: string | null
    os: string | null
    os_version: string | null
    kernel: string | null
    arch: string
    uptime_secs: number
    load_average: [number, number, number]
  }
  cpu: { brand: string; cores: number; usage: number; per_core: number[] }
  memory: { total: number; used: number; swap_total: number; swap_used: number }
  disks: { name: string; mount_point: string; file_system: string; total: number; available: number }[]
  process: { pid: number; version: string; memory: number; cpu_usage: number; uptime_secs: number; database: string }
  /** Configuration an operator should fix (e.g. CODEGEN_ROOT on a deployed server). */
  warnings?: string[]
}
