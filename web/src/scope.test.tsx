import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { fireEvent, render, screen } from '@testing-library/react'
import { useState } from 'react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { Firm } from './api/types'
import { AppliedFilters } from './components/AppliedFilters'
import { FilterPanel } from './components/FilterPanel'
import { DEFAULT_FILTERS, type Filters, activeFilterCount, fromSearch, toParams } from './filters'
import { describeIssue } from './firm/issues'
import { MembersSection } from './firm/MembersSection'
import { ScopeNote } from './firm/ScopeNote'

const TOGGLE = 'Include firms without advisory, retirement and investment services'

afterEach(() => vi.unstubAllGlobals())

describe('scope filter in the URL and API params', () => {
  it('off by default and left out of the URL', () => {
    expect(DEFAULT_FILTERS.include_out_of_scope).toBe(false)
    expect(fromSearch('').filters.include_out_of_scope).toBe(false)
    expect(toParams('', DEFAULT_FILTERS).has('include_out_of_scope')).toBe(false)
  })

  it('round-trips when on, and counts as a filter', () => {
    const f = { ...DEFAULT_FILTERS, include_out_of_scope: true }
    const p = toParams('', f)
    expect(p.get('include_out_of_scope')).toBe('true')
    expect(fromSearch(`?${p}`).filters).toEqual(f)
    expect(activeFilterCount(f)).toBe(1)
  })
})

describe('filter panel toggle', () => {
  function Panel() {
    const [filters, setFilters] = useState<Filters>(DEFAULT_FILTERS)
    return (
      <>
        <FilterPanel q="" filters={filters} onChange={setFilters} />
        <output data-testid="url">{toParams('', filters).toString()}</output>
      </>
    )
  }

  it('is off by default and turning it on adds include_out_of_scope', async () => {
    const fetch = vi.fn(async (_url: string) => new Response(JSON.stringify({ counts: { total: 0, network: {}, region: {}, type: {}, status: {}, service: {} }, network: [], region: [], type: [], status: [], service: [], query: null, active_only: { default: true }, has_location: { values: [true, false], default: null } })))
    vi.stubGlobal('fetch', fetch)
    render(
      <QueryClientProvider client={new QueryClient()}>
        <Panel />
      </QueryClientProvider>,
    )
    const toggle = screen.getByRole('switch', { name: new RegExp(TOGGLE) })
    expect(toggle).not.toBeChecked()
    expect(String(fetch.mock.calls[0][0])).not.toContain('include_out_of_scope')
    fireEvent.click(toggle)
    expect(toggle).toBeChecked()
    expect(screen.getByTestId('url')).toHaveTextContent('include_out_of_scope=true')
  })
})

describe('applied filter chip', () => {
  it('shows when out-of-scope firms are included, and removing it turns them off', () => {
    const onChange = vi.fn()
    vi.stubGlobal('fetch', vi.fn(async () => new Response('{}', { status: 500 })))
    render(
      <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
        <AppliedFilters q="" filters={{ ...DEFAULT_FILTERS, include_out_of_scope: true }} onChange={onChange} />
      </QueryClientProvider>,
    )
    fireEvent.click(screen.getByRole('button', { name: /Including firms without advisory, retirement and investment/ }))
    expect(onChange).toHaveBeenLastCalledWith(DEFAULT_FILTERS)
  })
})

describe('out-of-scope firm page', () => {
  const firm = (over: Partial<Firm>) => over as Firm

  it('explains why the firm is normally hidden, naming what it lacks', () => {
    render(<ScopeNote firm={firm({ in_scope: false, scope_missing: ['RETIREMENT_PLANNING', 'INVESTMENT'] })} />)
    const note = screen.getByRole('note')
    expect(note).toHaveTextContent('Normally hidden.')
    expect(note).toHaveTextContent("the seed doesn't list retirement planning or investment for this firm")
    expect(note).toHaveTextContent(TOGGLE)
  })

  it('says nothing for an in-scope firm (or an older server without the flag)', () => {
    const { container } = render(
      <>
        <ScopeNote firm={firm({ in_scope: true, scope_missing: [] })} />
        <ScopeNote firm={firm({})} />
      </>,
    )
    expect(container).toBeEmptyDOMElement()
  })

  it('describes the data issue', () => {
    expect(describeIssue({ issue: 'out_of_scope_services', detail: 'ADVISORY, MORTGAGES' })).toBe(
      'Out of scope: the seed lists advisory, mortgages, not all of advisory, retirement planning and investment.',
    )
    expect(describeIssue({ issue: 'out_of_scope_services', detail: '(none)' })).toMatch(/lists no services/)
  })

  it("a network's member list says how many out-of-scope members it leaves out", () => {
    render(<MembersSection members={{ count: 0, list: [], out_of_scope: 3 }} />)
    expect(screen.getByText(/Not listed: 3 members without advisory, retirement and investment services/)).toBeInTheDocument()
  })
})
