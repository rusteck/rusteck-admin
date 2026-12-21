import { useAuth } from '@/stores/auth'

export type FieldError = { field: string; message: string }

export class ApiError extends Error {
  readonly status: number
  readonly fields?: FieldError[]
  constructor(status: number, message: string, fields?: FieldError[]) {
    super(message)
    this.status = status
    this.fields = fields
  }
}

type Query = Record<string, string | number | undefined | null>

function queryString(query?: Query) {
  const params = new URLSearchParams()
  for (const [k, v] of Object.entries(query ?? {})) {
    if (v !== undefined && v !== null && v !== '') params.set(k, String(v))
  }
  const qs = params.toString()
  return qs ? `?${qs}` : ''
}

/** GETs a file with the session's token and saves it under the server's file name. */
async function download(path: string, query?: Query) {
  const token = useAuth.getState().token
  const res = await fetch(`/api${path}${queryString(query)}`, { headers: token ? { Authorization: `Bearer ${token}` } : {} })
  if (!res.ok) {
    const json = await res.json().catch(() => null)
    if (res.status === 401) useAuth.getState().logout()
    const fields = parseFields(json?.data)
    throw new ApiError(res.status, json?.msg ?? res.statusText, fields)
  }
  const name = /filename="([^"]+)"/.exec(res.headers.get('Content-Disposition') ?? '')?.[1] ?? 'download'
  const url = URL.createObjectURL(await res.blob())
  const a = document.createElement('a')
  a.href = url
  a.download = name
  a.click()
  setTimeout(() => URL.revokeObjectURL(url), 1000)
}

function parseFields(data: unknown): FieldError[] | undefined {
  if (!data || typeof data !== 'object' || !('fields' in data)) return undefined
  const fields = (data as { fields?: unknown }).fields
  if (!Array.isArray(fields)) return undefined
  return fields.filter(
    (f): f is FieldError =>
      !!f && typeof f === 'object' && typeof (f as FieldError).field === 'string' && typeof (f as FieldError).message === 'string',
  )
}

async function request<T>(method: string, path: string, body?: unknown, query?: Query): Promise<T> {
  const headers: Record<string, string> = {}
  const token = useAuth.getState().token
  if (token) headers.Authorization = `Bearer ${token}`
  const form = body instanceof FormData
  const blob = body instanceof Blob
  if (blob) headers['Content-Type'] = 'application/octet-stream'
  else if (body !== undefined && !form) headers['Content-Type'] = 'application/json'

  const res = await fetch(`/api${path}${queryString(query)}`, {
    method,
    headers,
    body: body === undefined ? undefined : form || blob ? body : JSON.stringify(body),
  })
  // 204: success with nothing to say (e.g. `POST /auth/unlock`).
  if (res.status === 204) return undefined as T
  const json = await res.json().catch(() => null)
  if (!res.ok || json?.code !== 0) {
    // Only when the token sent is still the session's: a request that went out with a token that
    // has since been replaced (signed in again in another tab) must not end the new session.
    if (res.status === 401 && useAuth.getState().token === token) useAuth.getState().logout()
    const fields = parseFields(json?.data)
    throw new ApiError(res.status, json?.msg ?? res.statusText, fields)
  }
  return json.data as T
}

export const api = {
  get: <T>(path: string, query?: Query) => request<T>('GET', path, undefined, query),
  post: <T>(path: string, body?: unknown) => request<T>('POST', path, body ?? {}),
  put: <T>(path: string, body?: unknown) => request<T>('PUT', path, body ?? {}),
  del: <T>(path: string, body?: unknown) => request<T>('DELETE', path, body),
  download,
  /** Multipart upload: each file goes in a `file` field. */
  upload: <T>(path: string, files: Iterable<File>) => {
    const form = new FormData()
    for (const f of files) form.append('file', f)
    return request<T>('POST', path, form)
  },
}