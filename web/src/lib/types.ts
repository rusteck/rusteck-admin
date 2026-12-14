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
}

export interface Me {
  id: number
  username: string
  nickname: string
  email: string | null
  phone: string | null
  avatar: string | null
  roles: RoleBrief[]
  is_admin: boolean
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
  created_at: string
}

export interface Role {
  id: number
  name: string
  code: string
  description: string | null
  user_count: number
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
}

export interface Stats {
  users: number
  roles: number
  menus: number
  apis: number
  operation_logs: number
}
