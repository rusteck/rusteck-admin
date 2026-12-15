import { describe, expect, it } from 'vitest'
import { filterParams } from './record-filters'

describe('filterParams', () => {
  it('drops empty values and keeps the rest as they are', () => {
    expect(filterParams({ status: '1', price_from: '', price_to: '20', in_stock: 'false' })).toEqual({
      status: '1',
      price_to: '20',
      in_stock: 'false',
    })
  })

  it('widens date-time ranges to whole local days', () => {
    const out = filterParams({ reviewed_at_from: '2026-12-01', reviewed_at_to: '2026-12-31', published_on_from: '2026-01-01' }, ['reviewed_at'])
    expect(out.reviewed_at_from).toBe(new Date('2026-12-01T00:00:00').toISOString())
    expect(out.reviewed_at_to).toBe(new Date('2026-12-31T23:59:59.999').toISOString())
    // Plain dates go through unchanged.
    expect(out.published_on_from).toBe('2026-01-01')
  })

  it('leaves a field named like a date-time field alone when it is not a range', () => {
    expect(filterParams({ reviewed_at: 'x' }, ['reviewed_at'])).toEqual({ reviewed_at: 'x' })
  })
})
