import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import App from '../App'
import type { Prospect } from '../api/types'

// The whole app on the overview: Back after opening a firm returns to the
// same page of prospects; changing a filter goes back to page 1.
const LIST: Prospect[] = Array.from({ length: 45 }, (_, i) => ({
  frn: String(700000 + i),
  name: `Firm ${String(i).padStart(2, '0')}`,
  town: null,
  region: 'London',
  advisers: null,
  phone: '020 7946 0000',
}))

function bp(page: number) {
  const top = LIST.slice((page - 1) * 20, page * 20)
  return {
    count: LIST.length,
    rules: ['Directly authorised: decides for itself, not through a network', 'Has a phone number'],
    listed: top.length,
    top,
    page,
    page_size: 20,
    offset: (page - 1) * 20,
    page_count: 3,
    by_advisers: false,
    filter: { prospects: true },
  }
}

function draw(url: string) {
  window.history.replaceState(null, '', url)
  vi.stubGlobal('scrollTo', () => {})
  const fetch = vi.fn(async (input: RequestInfo | URL) => {
    const u = new URL(String(input), 'http://x')
    const json = (v: unknown) => Response.json(v)
    if (u.pathname === '/api/meta') {
      return json({ is_demo: false, movements_enabled: false, movements_reason: 'x', people: 0, snapshots: 0, firms_with_advisers_counted: 0 })
    }
    if (u.pathname === '/api/prospects') return json(bp(Number(u.searchParams.get('page') ?? 1)))
    if (u.pathname === '/api/overview') {
      return json({
        total: 100,
        by_type: [],
        by_status: [],
        top_networks: [],
        by_region: [],
        placement: { placed: 0, not_placed: 100 },
        contact_fill: {
          phone: { filled: 0, share: 0 },
          email: { filled: 0, share: 0 },
          website: { filled: 0, share: 0 },
          postcode: { filled: 0, share: 0 },
        },
        network_concentration: { linked_ars: 0, top: [] },
        region_by_type: [],
        firm_size: { available: false, known: 0 },
        best_prospects: bp(1),
      })
    }
    if (u.pathname === '/api/filters') {
      return json({
        query: null,
        counts: { total: 100, network: {}, region: { London: 100 }, type: {}, status: {}, service: {}, business: {} },
        network: [],
        region: ['London'],
        type: [],
        status: [],
        service: [],
        business: [],
        has_location: { values: [true, false], default: null },
      })
    }
    return new Promise<Response>(() => {}) // the firm itself: still loading
  })
  vi.stubGlobal('fetch', fetch)
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <QueryClientProvider client={client}>
      <App />
    </QueryClientProvider>,
  )
}

const here = () => window.location.pathname + window.location.search
const pager = () => screen.getByRole('navigation', { name: 'Prospects pages' })

afterEach(() => {
  vi.unstubAllGlobals()
  window.history.replaceState(null, '', '/')
})

describe('best prospects pages in the app', () => {
  it('Back after opening a firm returns to the same page', async () => {
    draw('/overview?prospects_page=2')
    await waitFor(() => expect(pager()).toHaveTextContent('21–40 of 45'))
    fireEvent.click(within(screen.getByRole('table', { name: 'Best prospects' })).getByRole('link', { name: 'Firm 25' }))
    expect(here()).toBe('/firm/700025')
    act(() => window.history.back())
    await waitFor(() => expect(here()).toBe('/overview?prospects_page=2'))
    await waitFor(() => expect(pager()).toHaveTextContent('21–40 of 45'))
    expect(screen.getByRole('link', { name: 'Firm 25' })).toBeInTheDocument()
  })

  it('changing a filter goes back to page 1; the Search tab link has no prospects page', async () => {
    draw('/overview?region=London&prospects_page=3')
    await waitFor(() => expect(pager()).toHaveTextContent('41–45 of 45'))
    expect(screen.getByRole('link', { name: /^Search/ }).getAttribute('href')).not.toContain('prospects_page')
    fireEvent.click(screen.getByRole('button', { name: /Remove filter Region: London/ }))
    expect(here()).toBe('/overview')
    await waitFor(() => expect(pager()).toHaveTextContent('1–20 of 45'))
  })
})
