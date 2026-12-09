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
