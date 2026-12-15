import { afterEach, describe, expect, it, vi } from 'vitest'
import { fakeApi } from '@/test/render'
import { CHUNK_SIZE, uploadChunked } from './chunked-upload'

afterEach(() => vi.unstubAllGlobals())

describe('uploadChunked', () => {
  it('skips the pieces the server already has and sends the rest exactly', async () => {
    const size = CHUNK_SIZE * 2 + 10
    const file = new File([new Uint8Array(size)], 'big.zip', { lastModified: 42 })
    const api = fakeApi({
      'POST /files/chunked': { upload_id: 'u1-abc', chunk_size: CHUNK_SIZE, chunks: 3, received: [1] },
      'PUT /files/chunked/u1-abc/0': null,
      'PUT /files/chunked/u1-abc/2': null,
      'POST /files/chunked/u1-abc/complete': { id: 7, name: 'big.zip' },
    })
    vi.stubGlobal('fetch', api.fetch)
    const progress: number[] = []
    const saved = await uploadChunked<{ id: number }>(file, (n) => progress.push(n), 5)

    expect(saved.id).toBe(7)
    expect(api.calls[0].body).toEqual({ name: 'big.zip', size, chunk_size: CHUNK_SIZE, fingerprint: `big.zip:${size}:42`, category_id: 5 })
    const puts = api.calls.filter((c) => c.method === 'PUT')
    expect(puts.map((c) => c.url).sort()).toEqual(['/api/files/chunked/u1-abc/0', '/api/files/chunked/u1-abc/2'])
    const sizes = Object.fromEntries(puts.map((c) => [c.url.at(-1), (c.body as Blob).size]))
    expect(sizes).toEqual({ 0: CHUNK_SIZE, 2: 10 })
    // Starts from what was already there and ends at the whole file.
    expect(progress[0]).toBe(CHUNK_SIZE)
    expect(progress.at(-1)).toBe(size)
    expect(api.calls.at(-1)?.url).toBe('/api/files/chunked/u1-abc/complete')
  })

  it('stops at the first failed piece without completing', async () => {
    const file = new File([new Uint8Array(CHUNK_SIZE + 1)], 'a.zip')
    const api = fakeApi({ 'POST /files/chunked': { upload_id: 'u1-x', chunk_size: CHUNK_SIZE, chunks: 2, received: [] }, 'PUT /files/chunked/u1-x/0': null })
    vi.stubGlobal('fetch', api.fetch)
    await expect(uploadChunked(file, () => {})).rejects.toThrow()
    expect(api.calls.some((c) => c.url.endsWith('/complete'))).toBe(false)
  })
})
