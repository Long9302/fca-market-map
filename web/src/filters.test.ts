import { describe, expect, it } from 'vitest'
import { DEFAULT_FILTERS, activeFilterCount, fromSearch, toParams } from './filters'

describe('size, focus and prospect filters', () => {
  it('round-trip through the URL in API form; bad values are dropped', () => {
    const { filters } = fromSearch(
      '?advisers=2%E2%80%935&advisers=50%2B&headcount=11-50&focus=mixed&focus=other&prospects=true',
    )
    // The seed's headcount is ignored (old links), never written.
    expect(filters).toEqual({ ...DEFAULT_FILTERS, advisers: ['2-5', '50+'], focus: ['mixed'], prospects: true })
    expect(toParams('', filters).toString()).toBe('advisers=2-5&advisers=50%2B&focus=mixed&prospects=true')
    expect(activeFilterCount(filters)).toBe(4)
    expect(fromSearch('?prospects=staff').filters.prospects).toBe(false)
    // Old links' measure-specific prospects mean the one rule now.
    for (const old of ['advisers', 'headcount']) expect(fromSearch(`?prospects=${old}`).filters.prospects).toBe(true)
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
