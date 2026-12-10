import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { BestProspects, FirmSize, Meta, ObsidianMeta, OverviewResponse, Prospect } from '../api/types'
import { DEFAULT_FILTERS, type Filters } from '../filters'
import { NO_ADVISERS_YET, OverviewTab } from './OverviewTab'
import { prospectsPageOf, stripProspectsPage, withProspectsPage } from './prospectsPage'

const RULES = [
  'Directly authorised: decides for itself, not through a network',
  'Has a phone number',
]

function prospects(advisers: boolean): BestProspects {
  return {
    count: 25,
    rules: advisers ? [...RULES, '2 or more advisers (FCA Register)'] : RULES,
    listed: 2,
    by_advisers: advisers,
    top: [
      { frn: '111', name: 'Oak Wealth Ltd', town: 'LEEDS', region: 'Yorkshire and The Humber', advisers: advisers ? 9 : null, phone: '0113 496 0000' },
      { frn: '222', name: 'Ash Planning', town: null, region: null, advisers: advisers ? 2 : null, phone: '020 7946 0000' },
    ],
    filter: { prospects: true },
  }
}

const SIZE: FirmSize = {
  available: true,
  known: 90,
  bands: ['1', '2–5', '6–10', '11–50', '50+'].map((band, i) => ({ band, count: [30, 40, 10, 8, 2][i] })),
  zero: 0,
  unknown: 10,
  by_region: [
    { region: 'Wales', firms: 10, known: 10, sum: 40 },
    { region: 'London', firms: 40, known: 40, sum: 80 },
  ],
  by_network: [{ network_frn: '465124', name: 'Sense Network', firms: 20, known: 20, sum: 31 }],
}

/** The overview as the server sends it, with or without adviser counts. */
function overview(advisers: boolean, over: Partial<OverviewResponse> = {}): OverviewResponse {
  return {
    is_demo: false,
    total: 100,
    by_type: [
      { type: 'Directly authorised', count: 50 },
      { type: 'Appointed Representative', count: 45 },
      { type: 'Network', count: 5 },
    ],
    by_status: [],
    top_networks: [
      { network_frn: '195351', name: "St. James's Place", members: 30 },
      { network_frn: '465124', name: 'Sense Network', members: 20 },
    ],
    // Not in bar order: the chart sorts by firms, no region last.
    by_region: [
      { region: null, count: 50 },
      { region: 'Wales', count: 10 },
      { region: 'London', count: 40 },
    ],
    placement: { placed: 60, not_placed: 40 },
    contact_fill: {
      phone: { filled: 1, share: 0.01 },
      email: { filled: 0, share: 0 },
      website: { filled: 0, share: 0 },
      postcode: { filled: 0, share: 0 },
    },
    network_concentration: { linked_ars: 0, top: [] },
    region_by_type: [],
    firm_size: advisers ? SIZE : { available: false, known: 0 },
    best_prospects: prospects(advisers),
    ...over,
  }
}

const meta = (advisers: number, obsidian?: ObsidianMeta): Meta => ({
  is_demo: false,
  obsidian,
  movements_enabled: false,
  movements_reason: 'no people data yet',
  people: 0,
  snapshots: 0,
  firms_with_advisers_counted: advisers,
})

/** `list` as the API pages it: 20 a page, with the page fields. */
function paged(bp: BestProspects, list: Prospect[] | undefined, page: number): BestProspects {
  const all = list ?? bp.top
  const count = list ? list.length : bp.count
  const top = list ? all.slice((page - 1) * 20, page * 20) : page === 1 ? bp.top : []
  return { ...bp, count, top, listed: top.length, page, page_size: 20, offset: (page - 1) * 20, page_count: Math.ceil(count / 20) }
}

/** Serve /api/meta, /api/overview, /api/prospects, /api/filters and the
 *  export. `list`: every prospect, paged by /api/prospects. `at`: the page URL. */
function draw({ advisers = 0, filters = DEFAULT_FILTERS, data, list, at = '/overview', obsidian }: {
  advisers?: number
  obsidian?: ObsidianMeta
  filters?: Filters
  data?: unknown
  list?: Prospect[]
  at?: string
} = {}) {
  window.history.replaceState(null, '', at)
  const base = () => (data as OverviewResponse | undefined) ?? overview(advisers > 0)
  const fetch = vi.fn(async (input: RequestInfo | URL) => {
    const url = new URL(String(input), 'http://x')
    if (url.pathname === '/api/meta') return new Response(JSON.stringify(meta(advisers, obsidian)))
    if (url.pathname === '/api/overview') {
      const o = base()
      return new Response(JSON.stringify(o.best_prospects ? { ...o, best_prospects: paged(o.best_prospects, list, 1) } : o))
    }
    if (url.pathname === '/api/prospects') {
      const bp = base().best_prospects ?? prospects(advisers > 0)
      return new Response(JSON.stringify(paged(bp, list, Number(url.searchParams.get('page') ?? 1))))
    }
    if (url.pathname === '/api/filters') return new Response(JSON.stringify({ counts: { total: 25 } }))
    return new Response('frn\n', { headers: { 'content-type': 'text/csv' } })
  })
  vi.stubGlobal('fetch', fetch)
  const onFilters = vi.fn()
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  const { container, unmount } = render(
    <QueryClientProvider client={client}>
      <OverviewTab filters={filters} onFilters={onFilters} />
    </QueryClientProvider>,
  )
  const requested = () => fetch.mock.calls.map((c) => String(c[0])).filter((u) => u.startsWith('/api/overview'))
  return { onFilters, fetch, requested, container, unmount }
}

const chart = (title: string) => screen.getByText(title, { selector: '.panel-title' }).closest('figure')!
/** Each bar's button name ("label: value · note"). */
const bars = (title: string) =>
  within(chart(title))
    .getAllByRole('button')
    .map((b) => b.getAttribute('aria-label')!.replace(/\. Show only.*$/, ''))
const prospectsPanel = async () => (await screen.findByText('Best prospects')).closest('section')!

afterEach(() => {
  vi.unstubAllGlobals()
  window.history.replaceState(null, '', '/')
})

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
    draw({ data: { ...overview(false), firm_size: undefined } })
    expect(await screen.findByText(/Restart the server \(make dev\)/)).toBeInTheDocument()
  })

  it.each([0, 12])('never shows the seed headcount, staff or year founded; no measure (advisers: %i)', async (advisers) => {
    const { container, requested } = draw({ advisers })
    await screen.findByText('Best prospects')
    expect(container.textContent).not.toMatch(/headcount|staff|founded|seed estimate/i)
    expect(screen.queryByRole('radiogroup')).toBeNull()
    expect(requested().every((u) => !u.includes('measure'))).toBe(true)
  })
})

describe('who to call', () => {
  it('no adviser data: two rules, firms by name, no advisers column', async () => {
    draw()
    const panel = await prospectsPanel()
    expect(panel).toHaveTextContent('25 firms to call')
    const rules = within(panel).getByRole('list', { name: 'Rules' })
    expect([...rules.querySelectorAll('li')].map((l) => l.textContent)).toEqual([
      'Directly authorised: decides for itself, not through a network',
      'Has a phone number',
    ])
    expect(within(panel).getAllByRole('columnheader').map((h) => h.textContent)).toEqual(['Firm', 'Location', 'Phone'])
    const rows = within(panel).getAllByRole('row').slice(1)
    expect(rows.map((r) => [...r.querySelectorAll('td')].map((td) => td.textContent))).toEqual([
      ['Oak Wealth Ltd', 'Leeds, Yorkshire and The Humber', '0113 496 0000'],
      ['Ash Planning', 'Not known', '020 7946 0000'],
    ])
    expect(within(rows[0]).getByRole('link', { name: 'Oak Wealth Ltd' })).toHaveAttribute('href', '/firm/111')
    expect(within(rows[0]).getByRole('link', { name: '0113 496 0000' })).toHaveAttribute('href', 'tel:01134960000')
    expect(panel).toHaveTextContent('By name')
    expect(within(panel).getByRole('navigation', { name: 'Prospects pages' })).toHaveTextContent('1–20 of 25')
  })

  it('with adviser data: the advisers rule and column, most advisers first', async () => {
    draw({ advisers: 12 })
    const panel = await prospectsPanel()
    expect(within(panel).getByRole('list', { name: 'Rules' }).textContent).toContain('2 or more advisers (FCA Register)')
    const rows = within(panel).getAllByRole('row').slice(1)
    expect([...rows[0].querySelectorAll('td')].map((td) => td.textContent)).toEqual([
      'Oak Wealth Ltd',
      'Leeds, Yorkshire and The Humber',
      '9 advisers',
      '0113 496 0000',
    ])
    expect(panel).toHaveTextContent('Largest first (advisers; networks by member firms)')
  })

  it('"Export call list" exports exactly the prospects, with the current filters', async () => {
    const { fetch } = draw({ filters: { ...DEFAULT_FILTERS, region: ['London'] } })
    const button = await screen.findByRole('button', { name: 'Export call list (25 firms)' })
    URL.createObjectURL = vi.fn(() => 'blob:x')
    URL.revokeObjectURL = vi.fn()
    fireEvent.click(button)
    await waitFor(() => expect(fetch.mock.calls.some((c) => String(c[0]).startsWith('/api/export.csv'))).toBe(true))
    const url = String(fetch.mock.calls.find((c) => String(c[0]).startsWith('/api/export.csv'))![0])
    expect(url).toBe('/api/export.csv?region=London&prospects=true')
  })
})

describe('firm size', () => {
  it('without adviser data: one line, no charts', async () => {
    draw()
    await screen.findByText('Best prospects')
    expect(NO_ADVISERS_YET).toBe('Firm size by advisers will appear once FCA Register data is available.')
    expect(screen.getByText(NO_ADVISERS_YET)).toBeInTheDocument()
    expect(screen.queryByText('Adviser size bands')).toBeNull()
    expect(screen.queryByText('Pure vs mixed advice firms')).toBeNull()
    expect(screen.queryByText('Advisers by network (top 10)')).toBeNull()
  })

  it('with adviser data: bands and advisers by network, each a filter; no pure vs mixed', async () => {
    const { onFilters } = draw({ advisers: 12 })
    await screen.findByText('Adviser size bands')
    expect(screen.queryByText(NO_ADVISERS_YET)).toBeNull()
    fireEvent.click(within(chart('Adviser size bands')).getByRole('button', { name: /^2–5 advisers: 40 firms/ }))
    expect(onFilters).toHaveBeenLastCalledWith({ ...DEFAULT_FILTERS, advisers: ['2-5'] })
    expect(screen.queryByText('Pure vs mixed advice firms')).toBeNull()
    expect(screen.queryByText(/advice focus|pure advice|mixed/i)).toBeNull()
    fireEvent.click(within(chart('Advisers by network (top 10)')).getByRole('button', { name: /^Sense Network: 31 advisers/ }))
    expect(onFilters).toHaveBeenLastCalledWith({ ...DEFAULT_FILTERS, network: ['465124'] })
  })
})

describe('where and networks: firm counts', () => {
  it('region bars are firm counts, largest first, no region last', async () => {
    const { onFilters } = draw()
    await screen.findByText('Firms by region')
    expect(bars('Firms by region')).toEqual(['London: 40 firms', 'Wales: 10 firms'])
    expect(chart('Firms by region')).toHaveTextContent(/No region \(not placed\)50 firms$/)
    fireEvent.click(within(chart('Firms by region')).getByRole('button', { name: /^Wales: 10 firms/ }))
    expect(onFilters).toHaveBeenLastCalledWith({ ...DEFAULT_FILTERS, region: ['Wales'] })
  })

  it('with adviser data, regions add advisers as a second label (bars stay firms)', async () => {
    draw({ advisers: 12 })
    await screen.findByText('Firms by region')
    expect(bars('Firms by region')).toEqual(['London: 40 firms · 80 advisers', 'Wales: 10 firms · 40 advisers'])
  })

  it('networks: member firms per network', async () => {
    const { onFilters } = draw()
    await screen.findByText('Member firms by network (top 10)')
    expect(bars('Member firms by network (top 10)')).toEqual(["St. James's Place: 30 firms", 'Sense Network: 20 firms'])
    fireEvent.click(within(chart('Member firms by network (top 10)')).getByRole('button', { name: /^Sense Network/ }))
    expect(onFilters).toHaveBeenLastCalledWith({ ...DEFAULT_FILTERS, network: ['465124'] })
  })
})

describe('paging best prospects', () => {
  // 45 prospects by name: three pages (20, 20, 5).
  const LIST: Prospect[] = Array.from({ length: 45 }, (_, i) => ({
    frn: String(700000 + i),
    name: `Firm ${String(i).padStart(2, '0')}`,
    town: null,
    region: 'London',
    advisers: null,
    phone: '020 7946 0000',
  }))
  const pager = () => screen.getByRole('navigation', { name: 'Prospects pages' })
  const button = (name: string) => within(pager()).getByRole('button', { name })
  const firms = () =>
    within(screen.getByRole('table', { name: 'Best prospects' }))
      .getAllByRole('link')
      .filter((a) => a.getAttribute('href')?.startsWith('/firm/'))
      .map((a) => a.textContent)

  it('20 a page: pages 1 and 2 do not overlap, and the last page ends at the total', async () => {
    draw({ list: LIST })
    await waitFor(() => expect(pager()).toHaveTextContent('1–20 of 45'))
    expect(button('First page of prospects')).toBeDisabled()
    expect(button('Previous page of prospects')).toBeDisabled()
    const page1 = firms()
    expect(page1).toEqual(LIST.slice(0, 20).map((p) => p.name))

    fireEvent.click(button('Next page of prospects'))
    expect(window.location.search).toBe('?prospects_page=2')
    await waitFor(() => expect(pager()).toHaveTextContent('21–40 of 45'))
    const page2 = firms()
    expect(page2).toHaveLength(20)
    expect(page2.filter((n) => page1.includes(n))).toEqual([])
    expect(page2[0]).toBe('Firm 20')

    fireEvent.click(button('Last page of prospects'))
    await waitFor(() => expect(pager()).toHaveTextContent('41–45 of 45'))
    expect(firms()).toEqual(['Firm 40', 'Firm 41', 'Firm 42', 'Firm 43', 'Firm 44'])
    expect(button('Next page of prospects')).toBeDisabled()
    expect(button('Last page of prospects')).toBeDisabled()
    // Together: every prospect once, in order.
    expect([...page1, ...page2, ...firms()]).toEqual(LIST.map((p) => p.name))

    fireEvent.click(button('First page of prospects'))
    expect(window.location.search).toBe('')
    await waitFor(() => expect(pager()).toHaveTextContent('1–20 of 45'))
  })

  it('a shared link opens on its page; a page past the end goes to the last', async () => {
    draw({ list: LIST, at: '/overview?region=London&prospects_page=2' })
    await waitFor(() => expect(pager()).toHaveTextContent('21–40 of 45'))
    act(() => window.history.replaceState(null, '', '/overview?prospects_page=9'))
    act(() => window.dispatchEvent(new PopStateEvent('popstate')))
    await waitFor(() => expect(window.location.search).toBe('?prospects_page=3'))
    await waitFor(() => expect(pager()).toHaveTextContent('41–45 of 45'))
  })

  it('the buttons are keyboard buttons with labels', async () => {
    draw({ list: LIST })
    await waitFor(() => expect(pager()).toHaveTextContent('1–20 of 45'))
    const next = button('Next page of prospects')
    expect(next.tagName).toBe('BUTTON')
    expect(next).toHaveAttribute('type', 'button')
    next.focus()
    expect(next).toHaveFocus()
  })

  it('"View all in list" opens Search with the Best prospects filter (and the current filters)', async () => {
    draw({ list: LIST, filters: { ...DEFAULT_FILTERS, region: ['London'] } })
    const link = await screen.findByRole('link', { name: 'View all in list' })
    expect(link).toHaveAttribute('href', '/?region=London&prospects=true')
  })

  it('the page is not a filter: it is read, written and stripped on its own', () => {
    expect(prospectsPageOf('?prospects_page=3')).toBe(3)
    expect(prospectsPageOf('?prospects_page=0')).toBe(1)
    expect(prospectsPageOf('?prospects_page=x')).toBe(1)
    expect(withProspectsPage('?region=London', 2)).toBe('?region=London&prospects_page=2')
    expect(withProspectsPage('?region=London&prospects_page=2', 1)).toBe('?region=London')
    expect(stripProspectsPage('?prospects_page=4')).toBe('')
  })
})

describe('Obsidian status notes', () => {
  const STALE: ObsidianMeta = {
    state: 'stale',
    as_of: '2026-12-01T09:00:00Z',
    error: 'not authorised (Metabase refused the API key; check METABASE_API_KEY)',
  }
  const STALE_TEXT =
    'Obsidian status as of 1 December 2026. Latest update failed: not authorised (Metabase refused the API key; check METABASE_API_KEY)'

  it('says how old a kept list is, on the overview and in best prospects', async () => {
    const { unmount } = draw({ obsidian: STALE })
    await screen.findByText('Best prospects')
    const notes = await screen.findAllByText(STALE_TEXT)
    expect(notes).toHaveLength(2)
    notes.forEach((n) => expect(n).toHaveAttribute('role', 'note'))
    const panel = screen.getByText('Best prospects').closest('section')!
    expect(within(panel).getByText(STALE_TEXT)).toHaveClass('obsidian-note', 'small')
    expect(screen.queryByText(/customers may appear/)).toBeNull()
    unmount()
  })

  it('warns that customers may be prospects when the list was never loaded', async () => {
    const { unmount } = draw({ obsidian: { state: 'unknown', as_of: null, error: 'no answer from Metabase' } })
    const panel = (await screen.findByText('Best prospects')).closest('section')!
    const warning = await within(panel).findByRole('alert')
    expect(warning).toHaveTextContent("Obsidian customers couldn't be loaded; customers may appear in this list.")
    expect(screen.queryByText(/Obsidian status as of/)).toBeNull()
    unmount()
  })

  it('shows nothing when the list is fresh, off or unknown to the server', async () => {
    for (const obsidian of [{ state: 'ok', as_of: '2026-12-10T08:00:00Z', error: null } as ObsidianMeta, { state: 'off', as_of: null, error: null } as ObsidianMeta, undefined]) {
      const { unmount } = draw({ obsidian })
      await screen.findByText('Best prospects')
      expect(screen.queryByText(/Obsidian status as of/)).toBeNull()
      expect(screen.queryByText(/customers may appear/)).toBeNull()
      unmount()
    }
  })
})
