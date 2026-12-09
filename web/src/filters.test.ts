import { describe, expect, it } from 'vitest'
import { DEFAULT_FILTERS, activeFilterCount, fromSearch, toParams } from './filters'

describe('size, focus and prospect filters', () => {
  it('round-trip through the URL in API form; bad values are dropped', () => {
    const { filters } = fromSearch(
      '?advisers=2%E2%80%935&advisers=50%2B&headcount=11-50&headcount=huge&focus=mixed&focus=other&prospects=advisers',
    )
    expect(filters).toEqual({ ...DEFAULT_FILTERS, advisers: ['2-5', '50+'], headcount: ['11-50'], focus: ['mixed'], prospects: 'advisers' })
    expect(toParams('', filters).toString()).toBe('advisers=2-5&advisers=50%2B&headcount=11-50&focus=mixed&prospects=advisers')
    expect(activeFilterCount(filters)).toBe(5)
    expect(fromSearch('?prospects=staff').filters.prospects).toBeNull()
  })
})

describe('closed firms are gone', () => {
  it('active_only in an old link is ignored, and never written', () => {
    for (const v of ['false', 'true']) {
      const { filters } = fromSearch(`?active_only=${v}&region=London`)
      expect(filters).toEqual({ ...DEFAULT_FILTERS, region: ['London'] })
      expect(toParams('', filters).toString()).toBe('region=London')
      expect(activeFilterCount(filters)).toBe(1)
    }
    expect('active_only' in DEFAULT_FILTERS).toBe(false)
  })
})
