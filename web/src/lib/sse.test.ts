import { describe, expect, it } from 'vitest'
import { type ServerEvent, sseParser } from './sse'

describe('sseParser', () => {
  it('joins events split across chunks and skips keep-alives', () => {
    const seen: ServerEvent[] = []
    const feed = sseParser((e) => seen.push(e))
    feed(': keep-alive\n\nevent: unread\nda')
    expect(seen).toEqual([])
    feed('ta: {"unread":1}\n')
    feed('\ndata: a\ndata: b\n\n')
    expect(seen).toEqual([
      { event: 'unread', data: '{"unread":1}' },
      { event: 'message', data: 'a\nb' },
    ])
  })
})
