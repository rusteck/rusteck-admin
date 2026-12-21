import { afterEach, describe, expect, it, vi } from 'vitest'
import { useAuth } from '@/stores/auth'
import { api, ApiError } from './api'

afterEach(() => vi.unstubAllGlobals())

const answer = (status: number, body: unknown) => vi.fn(async () => new Response(JSON.stringify(body), { status }))

describe('api', () => {
  it('sends the token and unwraps data', async () => {
    useAuth.getState().setToken('t0k')
    const fetch = answer(200, { code: 0, msg: 'ok', data: { n: 1 } })
    vi.stubGlobal('fetch', fetch)
    await expect(api.get('/x', { page: 2, keyword: '', skip: undefined })).resolves.toEqual({ n: 1 })
    const [url, init] = fetch.mock.calls[0] as unknown as [string, RequestInit]
    expect(url).toBe('/api/x?page=2')
    expect((init.headers as Record<string, string>).Authorization).toBe('Bearer t0k')
  })

  it('turns failures into ApiError with the server message', async () => {
    vi.stubGlobal('fetch', answer(400, { code: 400, msg: 'name is required' }))
    const err = (await api.post('/x', {}).catch((e: unknown) => e)) as ApiError
    expect(err).toBeInstanceOf(ApiError)
    expect([err.status, err.message]).toEqual([400, 'name is required'])
  })

  it('takes 204 No Content as success', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => new Response(null, { status: 204 })))
    await expect(api.post('/auth/unlock', { password: 'x' })).resolves.toBeUndefined()
  })

  it('signs out on 401', async () => {
    useAuth.getState().setToken('old')
    vi.stubGlobal('fetch', answer(401, { code: 401, msg: 'unauthorized' }))
    await api.get('/me').catch(() => {})
    expect(useAuth.getState().token).toBeFalsy()
  })

  it('sends blobs as raw bytes', async () => {
    const fetch = answer(200, { code: 0, msg: 'ok', data: null })
    vi.stubGlobal('fetch', fetch)
    const blob = new Blob(['abc'])
    await api.put('/files/chunked/u/0', blob)
    const [, init] = fetch.mock.calls[0] as unknown as [string, RequestInit]
    expect(init.body).toBe(blob)
    expect((init.headers as Record<string, string>)['Content-Type']).toBe('application/octet-stream')
  })
})
