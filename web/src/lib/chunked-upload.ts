import { api } from '@/lib/api'

/** Files above this size go up in pieces, so a dropped connection loses one piece, not the file. */
export const CHUNK_SIZE = 4 * 1024 * 1024
const PARALLEL = 3

interface Session {
  upload_id: string
  chunk_size: number
  chunks: number
  received: number[]
}

/**
 * Uploads one file in pieces. Starting the same file again (same name, size and modified time)
 * resumes: the server reports the pieces it already has, and those are skipped.
 */
export async function uploadChunked<T>(
  file: File,
  onProgress: (sentBytes: number) => void,
  categoryId: number | null = null,
): Promise<T> {
  const s = await api.post<Session>('/files/chunked', {
    name: file.name,
    size: file.size,
    chunk_size: CHUNK_SIZE,
    fingerprint: `${file.name}:${file.size}:${file.lastModified}`,
    category_id: categoryId,
  })
  const have = new Set(s.received)
  const sizeOf = (i: number) => Math.min(s.chunk_size, file.size - i * s.chunk_size)
  let sent = s.received.reduce((n, i) => n + sizeOf(i), 0)
  onProgress(sent)
  const todo = Array.from({ length: s.chunks }, (_, i) => i).filter((i) => !have.has(i))
  const worker = async () => {
    for (let i = todo.shift(); i !== undefined; i = todo.shift()) {
      await api.put(`/files/chunked/${s.upload_id}/${i}`, file.slice(i * s.chunk_size, i * s.chunk_size + sizeOf(i)))
      sent += sizeOf(i)
      onProgress(sent)
    }
  }
  await Promise.all(Array.from({ length: PARALLEL }, worker))
  return api.post<T>(`/files/chunked/${s.upload_id}/complete`)
}
