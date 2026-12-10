import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { fireEvent, render, screen, within } from '@testing-library/react'
import { useState } from 'react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { FilterOptions, NetworkOption } from '../api/types'
import { FilterPanel } from '../components/FilterPanel'
import { DEFAULT_FILTERS, type Filters } from '../filters'
import { NetworkFacet } from './NetworkFacet'
import { networkOptions } from './networks'

// 20 networks; under region = Northern Ireland only three have firms (the
// real data: 9 of 155). Counts leave out options with no firms, as the API does.
const NETWORKS: NetworkOption[] = Array.from({ length: 20 }, (_, i) => ({
  frn: String(500000 + i),
  name: `Network ${String.fromCharCode(65 + i)}`,
  members: 100 - i,
}))
const ALL_COUNTS = Object.fromEntries(NETWORKS.map((n) => [n.frn, n.members]))
const NI_COUNTS = { '500003': 4, '500007': 2, '500011': 1 }

function response(url: string): FilterOptions {
  const ni = new URL(url, 'http://x').searchParams.getAll('region').includes('Northern Ireland')
  const net = ni ? NI_COUNTS : ALL_COUNTS
  return {
    query: null,
    counts: { total: ni ? 7 : 1000, network: net, region: { 'Northern Ireland': 7, London: 993 }, type: {}, status: {}, service: {}, business: { pure: ni ? 5 : 900, mixed: ni ? 2 : 100 } },
    network: NETWORKS,
    region: ['London', 'Northern Ireland'],
    type: [],
    status: [],
    service: [],
    business: [
      { value: 'pure', label: 'Pure advice' },
      { value: 'mixed', label: 'Advice + other services' },
    ],
    has_location: { values: [true, false], default: null },
  }
}

function Panel({ initial }: { initial: Filters }) {
  const [filters, setFilters] = useState(initial)
  return <FilterPanel q="" filters={filters} onChange={setFilters} />
}

function renderPanel(initial: Partial<Filters> = {}) {
  vi.stubGlobal('fetch', vi.fn(async (url: string) => new Response(JSON.stringify(response(url)))))
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <QueryClientProvider client={client}>
      <Panel initial={{ ...DEFAULT_FILTERS, ...initial }} />
    </QueryClientProvider>,
  )
}

const networkBox = () => screen.getByRole('group', { name: /^Network/ })
const listed = () => within(networkBox()).queryAllByRole('checkbox').map((c) => c.closest('label')!.querySelector('.check-label')!.textContent)

afterEach(() => vi.unstubAllGlobals())

describe('Network filter hides networks with no firms', () => {
  it('with region = Northern Ireland, no network with 0 firms is listed', async () => {
    renderPanel({ region: ['Northern Ireland'] })
    await screen.findByRole('group', { name: /^Network/ })
    expect(listed()).toEqual(['Network D', 'Network H', 'Network L'])
    // No "Show all" either: three fit.
    expect(within(networkBox()).queryByRole('button', { name: /Show all/ })).toBeNull()
  })

  it('updates live as another filter changes', async () => {
    renderPanel()
    await screen.findByRole('group', { name: /^Network/ })
    expect(within(networkBox()).getByRole('button', { name: 'Show all (12 more)' })).toBeInTheDocument()
    fireEvent.click(screen.getByRole('checkbox', { name: /Northern Ireland/ }))
    await vi.waitFor(() => expect(within(networkBox()).queryByText('Network A')).toBeNull())
    expect(listed()).toEqual(['Network D', 'Network H', 'Network L'])
  })
})

describe('NetworkFacet', () => {
  const opts = networkOptions(NETWORKS, [])
  const draw = (selected: string[], counts: Record<string, number> | undefined) =>
    render(<NetworkFacet options={networkOptions(NETWORKS, selected)} counts={counts} selected={selected} onChange={() => {}} />)

  it('keeps a selected network even when its count drops to 0, so it can be unticked', () => {
    draw(['500000'], NI_COUNTS)
    expect(listed()).toEqual(['Network D', 'Network H', 'Network L', 'Network A'])
    const a = screen.getByRole('checkbox', { name: /Network A/ })
    expect(a).toBeChecked()
  })

  it('search only finds networks with firms (and selected ones)', () => {
    draw(['500001'], NI_COUNTS)
    const box = screen.getByRole('searchbox', { name: 'Find a network by name or FRN' })
    fireEvent.change(box, { target: { value: 'Network' } })
    expect(listed()).toEqual(['Network D', 'Network H', 'Network L', 'Network B'])
    // Network E (FRN 500004) has no firms here: not found.
    fireEvent.change(box, { target: { value: '500004' } })
    expect(listed()).toEqual(['Network B'])
    expect(screen.getByText('No network matches “500004”.')).toBeInTheDocument()
    fireEvent.change(box, { target: { value: '500007' } })
    expect(listed()).toEqual(['Network H', 'Network B'])
  })

  it('"Show all" counts only networks with firms', () => {
    const counts = Object.fromEntries(NETWORKS.slice(0, 11).map((n) => [n.frn, 5]))
    draw([], counts)
    expect(listed()).toHaveLength(8)
    expect(screen.getByRole('button', { name: 'Show all (3 more)' })).toBeInTheDocument()
  })

  it('says so when no network has firms under the filters', () => {
    draw([], {})
    expect(screen.getByText('No networks match these filters')).toBeInTheDocument()
    expect(screen.queryAllByRole('checkbox')).toHaveLength(0)
  })

  it('lists every network until the counts arrive', () => {
    draw([], undefined)
    expect(screen.getByRole('button', { name: `Show all (${opts.length - 8} more)` })).toBeInTheDocument()
  })
})

describe('Business filter', () => {
  it('two options with live counts; choosing one filters', async () => {
    renderPanel()
    const box = await screen.findByRole('group', { name: /^Business/ })
    const rows = within(box).getAllByRole('checkbox').map((c) => c.closest('label')!.textContent)
    expect(rows).toEqual(['Pure advice900', 'Advice + other services100'])
    fireEvent.click(within(box).getByRole('checkbox', { name: /Advice \+ other services/ }))
    expect(within(box).getByRole('checkbox', { name: /Advice \+ other services/ })).toBeChecked()
    const calls = (fetch as unknown as ReturnType<typeof vi.fn>).mock.calls.map((c) => String(c[0]))
    expect(calls.some((u) => u.includes('business=mixed'))).toBe(true)
  })
})
