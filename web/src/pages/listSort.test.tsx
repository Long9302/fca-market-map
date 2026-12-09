import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import App from '../App'
import type { SearchResult } from '../api/types'
import { ADVISERS_LATER } from '../components/SortMenu'

// 60 firms (two pages of 50): Firm 00..Firm 59, with adviser counts that
// don't follow the name order, and no count for every tenth firm.
const FIRMS: SearchResult[] = Array.from({ length: 60 }, (_, i) => ({
  frn: String(100000 + i),
  name: `Firm ${String(i).padStart(2, '0')}`,
  town: 'LEEDS',
  postcode: null,
  type: 'Directly authorised',
  status: 'Authorised',
  is_active: true,
  active_state: 'active',
  match: null,
  network_name: null,
  network_frn: null,
  network_link_source: null,
  region: 'Yorkshire and The Humber',
  district: null,
  phone: null,
  advisers: i % 10 === 0 ? null : (i * 7) % 23,
}))
const TOP = FIRMS.reduce((a, b) => ((b.advisers ?? -1) > (a.advisers ?? -1) ? b : a))

/** The API's adviser order: no count last, ties by name. */
function sorted(sort: string | null): SearchResult[] {
  const byName = (a: SearchResult, b: SearchResult) => a.name!.localeCompare(b.name!)
  if (sort === 'advisers_desc' || sort === 'advisers_asc') {
    const sign = sort === 'advisers_desc' ? -1 : 1
    return [...FIRMS].sort(
      (a, b) =>
        Number(a.advisers === null) - Number(b.advisers === null) ||
        sign * ((a.advisers ?? 0) - (b.advisers ?? 0)) ||
        byName(a, b),
    )
  }
  return sort === '-name' ? [...FIRMS].sort((a, b) => byName(b, a)) : [...FIRMS].sort(byName)
}

let fetchMock: ReturnType<typeof vi.fn>

function draw(url: string, advisers: number) {
  window.history.replaceState(null, '', url)
  vi.stubGlobal('scrollTo', () => {})
  Element.prototype.scrollIntoView = () => {}
  fetchMock = vi.fn(async (input: RequestInfo | URL) => {
    const u = new URL(String(input), 'http://x')
    const p = u.searchParams
    if (u.pathname === '/api/meta') {
      return Response.json({ is_demo: false, movements_enabled: false, movements_reason: 'x', people: 0, snapshots: 0, firms_with_advisers_counted: advisers })
    }
    if (u.pathname === '/api/search') {
      const page = Number(p.get('page') ?? 1)
      const all = sorted(p.get('sort'))
      return Response.json({
        query: p.get('q'),
        total: all.length,
        page,
        page_size: 50,
        page_count: 2,
        results: all.slice((page - 1) * 50, page * 50),
      })
    }
    if (u.pathname === '/api/filters') {
      return Response.json({
        query: null,
        counts: { total: 60, network: {}, region: {}, type: {}, status: {}, service: {} },
        network: [],
        region: [],
        type: [],
        status: [],
        service: [],
        has_location: { values: [true, false], default: null },
      })
    }
    if (u.pathname === '/api/export.csv') return new Response('frn\n', { headers: { 'content-type': 'text/csv' } })
    return new Promise<Response>(() => {}) // the firm itself: still loading
  })
  vi.stubGlobal('fetch', fetchMock)
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <QueryClientProvider client={client}>
      <App />
    </QueryClientProvider>,
  )
}

const here = () => window.location.pathname + window.location.search
const sortBy = () => screen.getByRole('combobox', { name: 'Sort by' })
const firstRow = () => within(screen.getByRole('grid')).getAllByRole('row')[1]
const requests = (path: string) => fetchMock.mock.calls.map((c) => String(c[0])).filter((u) => u.startsWith(path))

beforeEach(() => localStorage.clear())
afterEach(() => vi.unstubAllGlobals())

describe('with adviser data', () => {
  it('Advisers column by default; "Advisers: high to low" sorts, goes in the URL, starts at page 1', async () => {
    draw('/?page=2', 12)
    await waitFor(() => expect(screen.getByRole('columnheader', { name: /Advisers/ })).toBeInTheDocument())
    expect(sortBy()).toHaveValue('name')
    fireEvent.change(sortBy(), { target: { value: 'advisers_desc' } })
    expect(here()).toBe('/?sort=advisers_desc')
    await waitFor(() => expect(firstRow()).toHaveTextContent(TOP.name!))
    expect(requests('/api/search').at(-1)).toContain('sort=advisers_desc')
    expect(screen.getByRole('columnheader', { name: /Advisers/ })).toHaveAttribute('aria-sort', 'descending')
  })

  it('clicking the Advisers header toggles high to low / low to high', async () => {
    draw('/', 12)
    const header = await screen.findByRole('columnheader', { name: /Advisers/ })
    fireEvent.click(within(header).getByRole('button'))
    expect(here()).toBe('/?sort=advisers_desc')
    await waitFor(() => expect(firstRow()).toHaveTextContent(TOP.name!))
    fireEvent.click(within(screen.getByRole('columnheader', { name: /Advisers/ })).getByRole('button'))
    expect(here()).toBe('/?sort=advisers_asc')
    await waitFor(() => expect(sortBy()).toHaveValue('advisers_asc'))
  })

  it('a shared link keeps the sort; searching or changing filters keeps it and goes back to page 1', async () => {
    draw('/?region=Yorkshire+and+The+Humber&page=2&sort=advisers_desc', 12)
    await waitFor(() => expect(sortBy()).toHaveValue('advisers_desc'))
    expect(requests('/api/search').at(-1)).toMatch(/page=2.*sort=advisers_desc|sort=advisers_desc.*page=2/)
    fireEvent.click(screen.getByRole('button', { name: /Remove filter .*Yorkshire/ }))
    expect(here()).toBe('/?sort=advisers_desc')

    const box = screen.getByRole('searchbox', { name: 'Search firms' })
    fireEvent.change(box, { target: { value: 'firm' } })
    fireEvent.keyDown(box, { key: 'Enter' })
    expect(here()).toBe('/?q=firm&sort=advisers_desc')
    await waitFor(() => expect(sortBy()).toHaveValue('advisers_desc'))
  })

  it('the CSV export follows the sort', async () => {
    draw('/?region=London&sort=advisers_asc', 12)
    const button = await screen.findByRole('button', { name: /Export CSV/ })
    URL.createObjectURL = vi.fn(() => 'blob:x')
    URL.revokeObjectURL = vi.fn()
    fireEvent.click(button)
    await waitFor(() => expect(requests('/api/export.csv')).toEqual(['/api/export.csv?region=London&sort=advisers_asc']))
  })

  it("the firm page's Previous / Next step through the sorted results", async () => {
    draw('/?sort=advisers_desc', 12)
    await waitFor(() => expect(firstRow()).toHaveTextContent(TOP.name!))
    const order = sorted('advisers_desc')
    act(() => {
      fireEvent.click(within(firstRow()).getByRole('link', { name: order[0].name! }))
    })
    expect(here()).toBe(`/firm/${order[0].frn}`)
    const next = await screen.findByRole('link', { name: 'Next ›' })
    expect(next).toHaveAttribute('href', `/firm/${order[1].frn}`)
    expect(screen.getByRole('link', { name: '← Back to results' })).toHaveAttribute('href', '/?sort=advisers_desc')
  })
})

describe('without adviser data (the real database today)', () => {
  it('adviser sorts are disabled with the reason; no Advisers column on offer', async () => {
    draw('/', 0)
    await waitFor(() => expect(requests('/api/meta').length).toBeGreaterThan(0))
    await screen.findByRole('grid')
    await waitFor(() => expect(screen.getByRole('option', { name: 'Advisers: high to low' })).toBeDisabled())
    for (const name of ['Advisers: high to low', 'Advisers: low to high']) {
      const option = screen.getByRole('option', { name })
      expect(option).toBeDisabled()
      expect(option).toHaveAttribute('title', ADVISERS_LATER)
    }
    expect(screen.queryByRole('columnheader', { name: /Advisers/ })).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: /Columns/ }))
    expect(screen.queryByRole('checkbox', { name: /Advisers/ })).toBeNull()
  })

  it('a shared link with Advisers in cols drops the column', async () => {
    draw('/?cols=advisers,phone', 0)
    await screen.findByRole('grid')
    await waitFor(() => expect(requests('/api/meta').length).toBeGreaterThan(0))
    expect(screen.queryByRole('columnheader', { name: /Advisers/ })).toBeNull()
    expect(screen.getByRole('columnheader', { name: 'Phone' })).toBeInTheDocument()
  })
})
