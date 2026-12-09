import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { AdvisersVsStaff, FirmSize, Meta, OverviewResponse } from '../api/types'
import { DEFAULT_FILTERS, type Filters } from '../filters'
import { approx } from './format'
import { OverviewTab } from './OverviewTab'

function firmSize(measure: 'advisers' | 'headcount', over: Partial<FirmSize> = {}): FirmSize {
  const staff = measure === 'headcount'
  return {
    measure,
    label: staff ? 'Headcount (seed estimate, not client-facing)' : 'Advisers (client-facing, FCA Register)',
    available: true,
    known: 90,
    bands: ['1', '2–5', '6–10', '11–50', '50+'].map((band, i) => ({ band, count: [30, 40, 10, 8, 2][i] })),
    zero: 0,
    unknown: 10,
    by_region: [
      { region: 'London', firms: 60, known: 55, sum: staff ? 1234 : 140 },
      { region: null, firms: 40, known: 35, sum: 3 },
    ],
    by_network: [{ network_frn: '465124', name: 'Sense Network', firms: 20, known: 20, sum: staff ? 86 : 31 }],
    focus: [
      { focus: 'pure', firms: 80, known: 75, sum: staff ? 900 : 120 },
      { focus: 'mixed', firms: 20, known: 15, sum: staff ? 400 : 23 },
    ],
    best_prospects: {
      count: 25,
      rules: [
        'Directly authorised: decides for itself, not through a network',
        'Pure advice: no accountancy, legal or software services',
        staff ? '2 or more staff (seed estimate; may include non-advisers)' : '2 or more advisers (FCA Register)',
        'Has a phone number',
      ],
      listed: 2,
      top: [
        { frn: '111', name: 'Oak Wealth Ltd', town: 'LEEDS', region: 'Yorkshire and The Humber', value: staff ? 40 : 9, phone: '0113 496 0000' },
        { frn: '222', name: 'Ash Planning', town: null, region: null, value: staff ? 12 : 2, phone: '020 7946 0000' },
      ],
      filter: { prospects: measure },
    },
    ...over,
  }
}

const AVS: AdvisersVsStaff = {
  available: true,
  staff_heavy_share: 0.1,
  staff_heavy: 1,
  points: [
    { frn: 'DEMO-F007', name: 'Demo Accountants & Wealth LLP', advice_focus: 'mixed', advisers: 1, staff: 90 },
    { frn: '111', name: 'Oak Wealth Ltd', advice_focus: 'pure', advisers: 9, staff: 40 },
  ],
}

function overview(measure: 'advisers' | 'headcount', over: Partial<OverviewResponse> = {}): OverviewResponse {
  return {
    total: 100,
    by_type: [
      { type: 'Directly authorised', count: 50 },
      { type: 'Appointed Representative', count: 45 },
      { type: 'Network', count: 5 },
    ],
    by_status: [],
    top_networks: [],
    by_region: [],
    placement: { placed: 60, not_placed: 40 },
    contact_fill: {
      phone: { filled: 1, share: 0.01 },
      email: { filled: 0, share: 0 },
      website: { filled: 0, share: 0 },
      postcode: { filled: 0, share: 0 },
    },
    network_concentration: { linked_ars: 0, top: [] },
    region_by_type: [],
    founded: { known: 0, by_decade: [] },
    size: undefined as unknown as OverviewResponse['size'],
    firm_size: firmSize(measure),
    advisers_vs_staff: measure === 'advisers' ? AVS : { ...AVS, available: false, points: [] },
    ...over,
  }
}

const meta = (advisers: number): Meta => ({
  is_demo: false,
  movements_enabled: false,
  movements_reason: 'no people data yet',
  people: 0,
  snapshots: 0,
  firms_with_advisers_counted: advisers,
})

/** Serve /api/meta, /api/overview (by measure), /api/filters and the export. */
function draw({ advisers = 0, filters = DEFAULT_FILTERS, data = overview }: { advisers?: number; filters?: Filters; data?: (m: 'advisers' | 'headcount') => unknown } = {}) {
  const fetch = vi.fn(async (input: RequestInfo | URL) => {
    const url = new URL(String(input), 'http://x')
    if (url.pathname === '/api/meta') return new Response(JSON.stringify(meta(advisers)))
    if (url.pathname === '/api/overview') {
      const m = url.searchParams.get('measure') === 'advisers' ? 'advisers' : 'headcount'
      return new Response(JSON.stringify(data(m)))
    }
    if (url.pathname === '/api/filters') return new Response(JSON.stringify({ counts: { total: 25 } }))
    return new Response('frn\n', { headers: { 'content-type': 'text/csv' } })
  })
  vi.stubGlobal('fetch', fetch)
  const onFilters = vi.fn()
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  render(
    <QueryClientProvider client={client}>
      <OverviewTab filters={filters} onFilters={onFilters} />
    </QueryClientProvider>,
  )
  const requested = () => fetch.mock.calls.map((c) => String(c[0])).filter((u) => u.startsWith('/api/overview'))
  return { onFilters, fetch, requested }
}

const chart = (title: string) => screen.getByText(title, { selector: '.panel-title' }).closest('figure')!

afterEach(() => vi.unstubAllGlobals())

describe('sections', () => {
  it('headline tiles, then who to call, firm size, where and networks, in that order', async () => {
    draw()
    await screen.findByText('Best prospects')
    expect(screen.getByLabelText('Headline figures')).toBeInTheDocument()
    expect(screen.getAllByRole('heading', { level: 2 }).map((h) => h.textContent)).toEqual([
      'Who to call',
      'Firm size',
      'Where',
      'Networks',
    ])
  })

  it('headline tiles: firms by type and placement, no active or closed tiles', async () => {
    draw()
    const tiles = await screen.findByLabelText('Headline figures')
    expect([...tiles.querySelectorAll('.tile-label')].map((t) => t.textContent)).toEqual([
      'Firms',
      'Directly authorised',
      'Appointed representatives',
      'Networks',
      'On map',
    ])
    expect(tiles).toHaveTextContent('Directly authorised50')
    expect(tiles).not.toHaveTextContent(/Closed|Active/)
  })

  it('asks for a restart when an older server sends no firm_size', async () => {
    draw({ data: (m) => ({ ...overview(m), firm_size: undefined }) })
    expect(await screen.findByText(/Restart the server \(make dev\)/)).toBeInTheDocument()
  })
})

describe('measure switch', () => {
  it('headcount until the FCA Register has advisers; every chart says seed estimate', async () => {
    const { requested } = draw({ advisers: 0 })
    await screen.findByText('Best prospects')
    expect(requested().every((u) => u.includes('measure=headcount'))).toBe(true)
    // A switch in every section header, advisers disabled with the reason.
    const switches = screen.getAllByRole('radiogroup', { name: 'Measure' })
    expect(switches).toHaveLength(4)
    for (const s of switches) {
      const [advisers, headcount] = within(s).getAllByRole('radio')
      expect(advisers).toBeDisabled()
      expect(headcount).toBeChecked()
      expect(s).toHaveTextContent('Advisers: awaiting FCA Register')
    }
    for (const title of [
      'Size bands (headcount, seed estimate)',
      'Pure vs mixed advice firms',
      'Firms by region',
      'Headcount by network (top 10, seed estimate)',
    ]) {
      const head = chart(title).querySelector('figcaption')!
      expect(head).toHaveTextContent('seed estimate')
      expect(head).not.toHaveTextContent('FCA Register')
    }
    expect(chart('Advisers vs staff')).toHaveTextContent('Advisers: awaiting FCA Register.')
  })

  it('defaults to advisers when available; switching re-asks for headcount, never both', async () => {
    const { requested } = draw({ advisers: 12 })
    await screen.findByText('Advisers by region')
    expect(requested().every((u) => u.includes('measure=advisers'))).toBe(true)
    for (const title of ['Adviser size bands', 'Advisers by region', 'Advisers by network (top 10)']) {
      expect(chart(title).querySelector('figcaption')).not.toHaveTextContent(/seed estimate|Headcount/)
    }
    expect(screen.getByRole('columnheader', { name: 'Advisers' })).toBeInTheDocument()
    // Switch in the "Where" header: every section follows.
    const where = screen.getAllByRole('radiogroup', { name: 'Measure' })[2]
    fireEvent.click(within(where).getByRole('radio', { name: 'Headcount (seed estimate)' }))
    await screen.findByText('Firms by region')
    expect(requested().at(-1)).toContain('measure=headcount')
    expect(screen.getByRole('columnheader', { name: 'Staff (seed estimate)' })).toBeInTheDocument()
    expect(screen.queryByText('Advisers by region')).toBeNull()
  })
})

describe('who to call', () => {
  it('count, plain-word rules, top firms with location, size and phone', async () => {
    draw({ advisers: 12 })
    const panel = (await screen.findByText('Best prospects')).closest('section')!
    expect(panel).toHaveTextContent('25 firms to call')
    expect(within(panel).getByRole('list', { name: 'Rules' }).textContent).toContain('Directly authorised: decides for itself')
    expect(within(panel).getByRole('list', { name: 'Rules' }).textContent).toContain('2 or more advisers (FCA Register)')
    const rows = within(panel).getAllByRole('row').slice(1)
    expect(rows.map((r) => [...r.querySelectorAll('td')].map((td) => td.textContent))).toEqual([
      ['Oak Wealth Ltd', 'Leeds, Yorkshire and The Humber', '9', '0113 496 0000'],
      ['Ash Planning', 'Not known', '2', '020 7946 0000'],
    ])
    expect(within(rows[0]).getByRole('link', { name: 'Oak Wealth Ltd' })).toHaveAttribute('href', '/firm/111')
    expect(within(rows[0]).getByRole('link', { name: '0113 496 0000' })).toHaveAttribute('href', 'tel:01134960000')
    expect(panel).toHaveTextContent('Top 2 of 25, largest first')
  })

  it('"Export call list" exports exactly the prospects, with the current filters', async () => {
    const { fetch } = draw({ advisers: 12, filters: { ...DEFAULT_FILTERS, region: ['London'] } })
    const button = await screen.findByRole('button', { name: 'Export call list (25 firms)' })
    URL.createObjectURL = vi.fn(() => 'blob:x')
    URL.revokeObjectURL = vi.fn()
    fireEvent.click(button)
    await waitFor(() => expect(fetch.mock.calls.some((c) => String(c[0]).startsWith('/api/export.csv'))).toBe(true))
    const url = String(fetch.mock.calls.find((c) => String(c[0]).startsWith('/api/export.csv'))![0])
    expect(url).toBe('/api/export.csv?region=London&prospects=advisers')
  })
})

describe('firm size', () => {
  it('advisers vs staff: staff-heavy firms side by side, mixed highlighted', async () => {
    draw({ advisers: 12 })
    await screen.findByText('Advisers vs staff')
    const fig = chart('Advisers vs staff')
    const rows = within(fig).getAllByRole('row').slice(1)
    expect(rows).toHaveLength(1)
    expect(rows[0]).toHaveTextContent('Demo Accountants & Wealth LLP90 staff · 1 adviserMixed')
    expect(rows[0]).toHaveClass('avs-mixed')
  })

  it('pure vs mixed: firms and the measure, in the same chart only by one measure', async () => {
    draw({ advisers: 12 })
    await screen.findByText('Pure vs mixed advice firms')
    expect([...chart('Pure vs mixed advice firms').querySelectorAll('.bar-value')].map((b) => b.textContent)).toEqual([
      '80 firms · 120 advisers',
      '20 firms · 23 advisers',
    ])
  })
})

describe('clicking a bar applies its filter', () => {
  it('size band, advice focus, region and network', async () => {
    const { onFilters } = draw({ advisers: 12 })
    await screen.findByText('Adviser size bands')
    fireEvent.click(within(chart('Adviser size bands')).getByRole('button', { name: /^2–5 advisers: 40 firms/ }))
    expect(onFilters).toHaveBeenLastCalledWith({ ...DEFAULT_FILTERS, advisers: ['2-5'] })
    fireEvent.click(within(chart('Pure vs mixed advice firms')).getByRole('button', { name: /^Mixed/ }))
    expect(onFilters).toHaveBeenLastCalledWith({ ...DEFAULT_FILTERS, focus: ['mixed'] })
    fireEvent.click(within(chart('Advisers by region')).getByRole('button', { name: /^London/ }))
    expect(onFilters).toHaveBeenLastCalledWith({ ...DEFAULT_FILTERS, region: ['London'] })
    // No region: shown, but not a filter.
    expect(within(chart('Advisers by region')).getByText('No region (not placed)').closest('button')).toBeNull()
    fireEvent.click(within(chart('Advisers by network (top 10)')).getByRole('button', { name: /^Sense Network/ }))
    expect(onFilters).toHaveBeenLastCalledWith({ ...DEFAULT_FILTERS, network: ['465124'] })
  })

  it('headcount bands set the headcount filter, rounded sums say so', async () => {
    const { onFilters } = draw()
    await screen.findByText('Size bands (headcount, seed estimate)')
    fireEvent.click(within(chart('Size bands (headcount, seed estimate)')).getByRole('button', { name: /^50\+ staff/ }))
    expect(onFilters).toHaveBeenLastCalledWith({ ...DEFAULT_FILTERS, headcount: ['50+'] })
    expect(chart('Firms by region').querySelector('.bar-value')).toHaveTextContent('60 firms · ~1,234 staff, seed estimate')
  })
})

describe('format helpers', () => {
  it('approx rounds staff to the nearest 10', () => {
    expect(approx(1234)).toBe('≈ 1,230')
    expect(approx(1235)).toBe('≈ 1,240')
    expect(approx(3)).toBe('< 10')
    expect(approx(0)).toBe('≈ 0')
  })
})

describe('region chart', () => {
  const widths = (fig: HTMLElement) => [...fig.querySelectorAll<HTMLElement>('.bar-fill')].map((b) => b.style.width)
  const data = (m: 'advisers' | 'headcount') =>
    overview(m, {
      firm_size: firmSize(m, {
        // Sorted by staff, as the API sends it: Wales has more staff, fewer firms.
        by_region: [
          { region: 'Wales', firms: 10, known: 10, sum: m === 'headcount' ? 500 : 40 },
          { region: 'London', firms: 40, known: 40, sum: m === 'headcount' ? 200 : 80 },
          { region: null, firms: 50, known: 5, sum: 3 },
        ],
      }),
    })

  it('headcount: bars are firm counts, largest first; staff is a secondary seed-estimate label', async () => {
    draw({ data })
    await screen.findByText('Firms by region')
    const fig = chart('Firms by region')
    expect([...fig.querySelectorAll('.bar')].map((b) => b.textContent)).toEqual([
      'London40 firms · ~200 staff, seed estimate',
      'Wales10 firms · ~500 staff, seed estimate',
      'No region (not placed)50 firms · ~3 staff, seed estimate',
    ])
    // Length by firms: London 40 of 50, Wales 10 of 50.
    expect(widths(fig)).toEqual(['80%', '20%', '100%'])
    expect(fig.querySelector('.bar-note')).toHaveTextContent('~200 staff, seed estimate')
    expect(within(fig).getByRole('button', { name: /^London: 40 firms · ~200 staff, seed estimate/ })).toBeInTheDocument()
  })

  it('advisers: bars are adviser counts, no staff estimate', async () => {
    draw({ advisers: 12, data })
    await screen.findByText('Advisers by region')
    const fig = chart('Advisers by region')
    expect([...fig.querySelectorAll('.bar')].map((b) => b.textContent)).toEqual([
      'London80 advisers · 40 firms',
      'Wales40 advisers · 10 firms',
      'No region (not placed)3 advisers · 50 firms',
    ])
    expect(widths(fig)).toEqual(['100%', '50%', '3.75%'])
    expect(fig).not.toHaveTextContent(/staff|seed estimate/)
  })
})
