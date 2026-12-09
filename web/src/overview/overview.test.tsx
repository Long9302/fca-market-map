import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { OverviewResponse, SizeMeasure } from '../api/types'
import { DEFAULT_FILTERS, type Filters } from '../filters'
import { approx, decades, niceMax } from './format'
import { OverviewTab } from './OverviewTab'

const BANDS = ['0', '1', '2–5', '6–10', '11–50', '50+', 'Unknown']

function measure(over: Partial<SizeMeasure> = {}): SizeMeasure {
  return {
    known: 90,
    bands: BANDS.map((band, i) => ({ band, count: [0, 30, 40, 10, 8, 2, 10][i] })),
    by_region: [
      { region: 'London', firms: 60, known: 55, sum: 1234 },
      { region: null, firms: 40, known: 35, sum: 3 },
    ],
    by_network: [{ network_frn: '465124', name: 'Sense Network', firms: 20, known: 20, sum: 86 }],
    by_type: [
      { type: 'Directly authorised', firms: 50, known: 48, sum: 240, average: 5 },
      { type: 'Appointed Representative', firms: 45, known: 40, sum: 100, average: 2.5 },
      { type: 'Network', firms: 5, known: 2, sum: 100, average: 50 },
    ],
    bands_by_region: [
      { region: 'London', counts: [0, 20, 20, 5, 5, 2, 8], total: 60 },
      { region: null, counts: [0, 10, 20, 5, 3, 0, 2], total: 40 },
    ],
    ...over,
  }
}

function overview(over: Partial<OverviewResponse> = {}): OverviewResponse {
  return {
    total: 100,
    by_type: [
      { type: 'Directly authorised', count: 50 },
      { type: 'Appointed Representative', count: 45 },
      { type: 'Network', count: 5 },
    ],
    by_status: [],
    by_active: { active: 90, closed: 5, unknown: 5 },
    top_networks: [],
    by_region: [],
    placement: { placed: 60, not_placed: 40 },
    contact_fill: {
      phone: { filled: 1, share: 0.01 },
      email: { filled: 0, share: 0 },
      website: { filled: 0, share: 0 },
      postcode: { filled: 0, share: 0 },
    },
    network_concentration: {
      linked_ars: 40,
      top: [
        { network_frn: '465124', name: 'Sense Network', ars: 20, cumulative_share: 0.5 },
        { network_frn: '195351', name: 'Other Network', ars: 10, cumulative_share: 0.75 },
      ],
    },
    region_by_type: [
      { region: 'London', da: 30, ar: 25, network: 5, total: 60 },
      { region: 'Northern Ireland', da: 10, ar: 5, network: 0, total: 15 },
      { region: null, da: 10, ar: 15, network: 0, total: 25 },
    ],
    founded: {
      known: 70,
      by_decade: [
        { decade: 1890, count: 1 },
        { decade: 1940, count: 2 },
        { decade: 1990, count: 30 },
        { decade: 2010, count: 37 },
      ],
    },
    size: { bands: BANDS, client_facing_available: false, headcount: measure(), client_facing: measure({ known: 0 }) },
    ...over,
  }
}

function draw(data: unknown, filters: Filters = DEFAULT_FILTERS) {
  vi.stubGlobal('fetch', vi.fn(async () => new Response(JSON.stringify(data))))
  const onFilters = vi.fn()
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  render(
    <QueryClientProvider client={client}>
      <OverviewTab filters={filters} onFilters={onFilters} />
    </QueryClientProvider>,
  )
  return onFilters
}

const chart = (title: string) => screen.getByText(title, { selector: '.panel-title' }).closest('figure')!

afterEach(() => vi.unstubAllGlobals())

describe('market structure', () => {
  it('one stacked bar with each type labelled with its count and percentage', async () => {
    draw(overview())
    const fig = (await screen.findByText('Market structure')).closest('figure')!
    const legend = within(fig).getByRole('list', { name: 'Key' })
    expect([...legend.querySelectorAll('li')].map((l) => l.textContent)).toEqual([
      'Directly authorised50 · 50%',
      'Appointed representative45 · 45%',
      'Network5 · 5%',
    ])
    expect(within(fig).getByRole('img').getAttribute('aria-label')).toBe(
      'Directly authorised 50 (50%), Appointed representative 45 (45%), Network 5 (5%)',
    )
  })
})

describe('network concentration', () => {
  it('bars with a cumulative share line; each network listed with count and running %', async () => {
    draw(overview())
    await screen.findByText('Network concentration')
    const fig = chart('Network concentration')
    expect(within(fig).getByText(/Cumulative share of linked ARs \(right, %\)/)).toBeInTheDocument()
    expect(fig.querySelectorAll('.pareto-fill')).toHaveLength(2)
    expect(fig.querySelector('.pareto-line')).not.toBeNull()
    const rows = within(fig).getAllByRole('button')
    expect(rows.map((r) => r.textContent)).toEqual(['1Sense Network20 · 50%', '2Other Network10 · 75%'])
  })

  it('clicking a bar (or its row) applies that network filter', async () => {
    const onFilters = draw(overview())
    await screen.findByText('Network concentration')
    const fig = chart('Network concentration')
    fireEvent.click(fig.querySelectorAll('.pareto-bar')[1])
    expect(onFilters).toHaveBeenLastCalledWith({ ...DEFAULT_FILTERS, network: ['195351'] })
    fireEvent.click(within(fig).getByRole('button', { name: /^Sense Network: 20 ARs, cumulative 50%/ }))
    expect(onFilters).toHaveBeenLastCalledWith({ ...DEFAULT_FILTERS, network: ['465124'] })
  })
})

describe('region by type', () => {
  it('DA and AR per region, in the order given (largest first), with a legend', async () => {
    const onFilters = draw(overview())
    await screen.findByText('Region by type')
    const fig = chart('Region by type')
    expect(within(fig).getByRole('list', { name: 'Key' })).toHaveTextContent('Directly authorisedAppointed representative')
    const london = within(fig).getByRole('button', { name: /^London: Directly authorised 30, Appointed representative 25/ })
    expect(london).toHaveTextContent('55')
    fireEvent.click(london)
    expect(onFilters).toHaveBeenLastCalledWith({ ...DEFAULT_FILTERS, region: ['London'] })
    // No region: shown, but not a filter.
    expect(within(fig).getByText('No region (not placed)').closest('button')).toBeNull()
  })
})

describe('firm age', () => {
  it('by decade, with how many firms have a year founded', async () => {
    draw(overview())
    await screen.findByText('Firm age')
    const fig = chart('Firm age')
    expect(fig).toHaveTextContent('Year founded known for 70 of 100 firms')
    expect([...fig.querySelectorAll('.column-label')].map((c) => c.textContent)).toEqual(['Before 1950', '1990s', '2010s'])
  })

  it('groups decades before 1950', () => {
    expect(decades([{ decade: 1820, count: 1 }, { decade: 1900, count: 2 }, { decade: 1950, count: 3 }])).toEqual([
      { key: 'early', label: 'Before 1950', value: 3 },
      { key: '1950', label: '1950s', value: 3 },
    ])
  })
})

const SIZE_TITLES = ['Firm size bands', 'Estimated staff by region', 'Estimated staff by network (top 10)', 'Average firm size by type', 'Size bands by region']

describe('size charts and the measure switch', () => {
  it('every size chart has its own switch; client-facing waits for the FCA Register', async () => {
    draw(overview())
    await screen.findByText('Firm size bands')
    for (const title of SIZE_TITLES) {
      const fig = chart(title)
      const head = fig.querySelector('figcaption')!
      expect(head).toHaveTextContent('seed estimate, not client-facing')
      const radios = within(fig).getAllByRole('radio')
      expect(radios).toHaveLength(2)
      expect(radios[0]).toBeChecked()
      expect(radios[1]).toBeDisabled()
      expect(within(fig).getByText(/awaiting FCA Register/)).toBeInTheDocument()
    }
  })

  it('size bands by firm count; staff by region rounded to 10, next to firm counts', async () => {
    draw(overview())
    await screen.findByText('Firm size bands')
    expect([...chart('Firm size bands').querySelectorAll('.bar')].map((b) => b.textContent)).toEqual([
      '1 staff30 firms',
      '2–5 staff40 firms',
      '6–10 staff10 firms',
      '11–50 staff8 firms',
      'More than 50 staff2 firms',
      'Not known10 firms',
    ])
    expect([...chart('Estimated staff by region').querySelectorAll('.bar-value')].map((b) => b.textContent)).toEqual([
      '≈ 1,230 · 60 firms',
      '< 10 · 40 firms',
    ])
    expect(chart('Estimated staff by network (top 10)')).toHaveTextContent('Sense Network≈ 90 · 20 firms')
    expect(chart('Average firm size by type')).toHaveTextContent(
      'Directly authorised5 (48 of 50 firms)Appointed representative2.5 (40 of 45 firms)Network50 (2 of 5 firms)',
    )
  })

  it('bands by region: stacked, with a legend naming every band', async () => {
    draw(overview())
    await screen.findByText('Size bands by region')
    const fig = chart('Size bands by region')
    expect(within(fig).getByRole('list', { name: 'Key' }).textContent).toBe(
      '1 staff2–5 staff6–10 staff11–50 staffMore than 50 staffNot known',
    )
    expect(within(fig).getByRole('button', { name: /^London: 1 staff 20, 2–5 staff 20/ })).toHaveTextContent('60')
  })

  it('once FCA client-facing counts exist, a chart switches to them alone', async () => {
    const cf = measure({ known: 12, by_region: [{ region: 'London', firms: 60, known: 12, sum: 37 }] })
    draw(overview({ size: { bands: BANDS, client_facing_available: true, headcount: measure(), client_facing: cf } }))
    await screen.findByText('Estimated staff by region')
    const fig = chart('Estimated staff by region')
    const [, clientFacing] = within(fig).getAllByRole('radio')
    expect(clientFacing).toBeEnabled()
    expect(within(fig).queryByText(/awaiting FCA Register/)).toBeNull()
    fireEvent.click(clientFacing)
    // The subtitle names only the chosen measure (the switch still offers both).
    const subtitle = fig.querySelector('.chart-subtitle')!
    expect(subtitle).toHaveTextContent('Client-facing count from the FCA Register')
    expect(subtitle).not.toHaveTextContent(/seed estimate|Headcount/)
    expect(fig.querySelector('.bar-value')).toHaveTextContent('≈ 40 · 60 firms')
    // Other charts keep their own choice.
    expect(chart('Firm size bands').querySelector('figcaption')).toHaveTextContent('seed estimate, not client-facing')
  })
})

describe('older server', () => {
  it('asks for a restart instead of failing when the chart data is missing', async () => {
    const old: Partial<OverviewResponse> = overview()
    delete old.size
    delete old.network_concentration
    delete old.region_by_type
    delete old.founded
    draw(old)
    expect(await screen.findByText(/Restart the server \(make dev\)/)).toBeInTheDocument()
    expect(screen.queryByText('Market structure')).toBeNull()
  })
})

describe('format helpers', () => {
  it('approx rounds staff to the nearest 10', () => {
    expect(approx(1234)).toBe('≈ 1,230')
    expect(approx(1235)).toBe('≈ 1,240')
    expect(approx(3)).toBe('< 10')
    expect(approx(0)).toBe('≈ 0')
  })

  it('niceMax picks a round axis top', () => {
    expect(niceMax(612)).toBe(1000)
    expect(niceMax(140)).toBe(200)
    expect(niceMax(20)).toBe(20)
    expect(niceMax(21)).toBe(25)
  })
})
