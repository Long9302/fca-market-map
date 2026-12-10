import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen, within } from '@testing-library/react'
import type { ReactNode } from 'react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { Firm, NetworkChanges as Changes, Person, PersonHit } from './api/types'
import { NO_PEOPLE, PeopleExportButton } from './components/PeopleExportButton'
import { PeopleResults } from './components/PeopleResults'
import { DEFAULT_FILTERS, activeFilterCount, fromSearch, listSearch } from './filters'
import { DisciplinarySection, NetworkHistorySection, PeopleSection } from './firm/RegisterSections'
import { NetworkChanges } from './overview/NetworkChanges'
import { PersonDetails, PersonPage } from './pages/PersonPage'
import { matchRoute, personPath } from './router'

afterEach(() => vi.unstubAllGlobals())

function withClient(ui: ReactNode, body: (url: string) => [number, unknown]) {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const [status, json] = body(String(input))
      return new Response(JSON.stringify(json), { status, headers: { 'Content-Type': 'application/json' } })
    }),
  )
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(<QueryClientProvider client={client}>{ui}</QueryClientProvider>)
}

const PERSON: Person = {
  irn: 'EXM00046',
  name: 'Rebecca Allen',
  status: 'Approved by regulator',
  workplace_firm: '44 Financial Limited',
  workplace_location: 'Leeds',
  firms: [
    { frn: '517309', name: '44 Financial Limited', type: 'Directly authorised', status: 'Approved by regulator', customer_facing: true, effective_from: null, effective_to: null, current: true, loaded: true },
    { frn: '562475', name: 'Kingfisher Financial Planning LLP', type: null, status: 'Approved by regulator', customer_facing: false, effective_from: '2019-01-01', effective_to: '2023-01-31', current: false, loaded: true },
    { frn: '900099', name: null, type: null, status: null, customer_facing: false, effective_from: null, effective_to: null, current: true, loaded: false },
  ],
}

describe('person page', () => {
  it('has its own route', () => {
    expect(personPath('EXM00046')).toBe('/person/EXM00046')
    expect(matchRoute('/person/EXM00046')).toEqual({ page: 'person', irn: 'EXM00046' })
  })

  it('name, status, workplace and firms, current then previous, linked when in the data', () => {
    render(<PersonDetails person={PERSON} />)
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('Rebecca Allen')
    expect(screen.getByText('IRN EXM00046')).toBeInTheDocument()
    expect(document.body).toHaveTextContent('Workplace location44 Financial Limited, Leeds')
    const current = screen.getByRole('list', { name: 'Current firms' })
    expect(within(current).getByRole('link', { name: '44 Financial Limited' })).toHaveAttribute('href', '/firm/517309')
    expect(current).toHaveTextContent('customer-facing (unconfirmed)')
    expect(current).toHaveTextContent("FRN 900099 900099 · not in the map's scope")
    expect(within(current).getAllByRole('link')).toHaveLength(1)
    const previous = screen.getByRole('list', { name: 'Previous firms' })
    expect(previous).toHaveTextContent('Kingfisher Financial Planning LLP 562475 · Approved by regulator · from 1 January 2019 to 31 January 2023')
  })

  it('an unknown IRN shows the normal not-found page', async () => {
    withClient(<PersonPage irn="NOPE123" />, () => [404, { error: 'no person with IRN NOPE123' }])
    expect(await screen.findByRole('heading', { name: 'Not found' })).toBeInTheDocument()
    expect(screen.getByText('No person with IRN NOPE123 in the data.')).toBeInTheDocument()
  })
})

const HITS: PersonHit[] = [
  { irn: 'EXM00003', name: 'Isla Johnson', status: 'Approved by regulator', firms: [{ frn: '1', name: 'PW & Partners Ltd', current: true }, { frn: '2', name: 'Old Firm Ltd', current: false }] },
]

describe('people in search results', () => {
  it('each person links to their page, with their firms', () => {
    render(<PeopleResults q="EXM00003" people={HITS} total={1} />)
    const section = screen.getByRole('region', { name: 'People' })
    expect(section).toHaveTextContent('1 person matching “EXM00003”')
    expect(within(section).getByRole('link', { name: 'Isla Johnson' })).toHaveAttribute('href', '/person/EXM00003')
    expect(within(section).getByRole('link', { name: 'PW & Partners Ltd' })).toHaveAttribute('href', '/firm/1')
    expect(section).toHaveTextContent('Old Firm Ltd (previous)')
  })

  it('nothing without people (the seed) or a query', () => {
    const { container } = render(<PeopleResults q="smith" people={[]} total={0} />)
    expect(container).toBeEmptyDOMElement()
    const old = render(<PeopleResults q="smith" people={undefined} total={0} />)
    expect(old.container).toBeEmptyDOMElement()
  })
})

const CHANGES: Changes = {
  available: true,
  joined: {
    count: 34, months: 6, since: '2024-06-15', until: '2024-12-15', not_loaded: 1,
    examples: [{ frn: '433338', name: 'FLM', network_frn: '195351', network_name: "St. James's Place", date: '2024-12-15' }],
    filter: { network_change: 'joined_6m' },
  },
  left: { count: 0, months: 12, since: '2024-12-14', until: '2025-12-14', not_loaded: 25, examples: [], filter: { network_change: 'left_12m' } },
}

describe('network changes panel', () => {
  it('counts, window, dated examples and a list link with the same filters', () => {
    const filters = { ...DEFAULT_FILTERS, region: ['London'] }
    render(<NetworkChanges changes={CHANGES} filters={filters} />)
    const joined = screen.getByRole('group', { name: /joined a network/ })
    expect(joined).toHaveTextContent('34 firms joined a network in the last 6 months')
    expect(joined).toHaveTextContent('15 June 2024 to 15 December 2024')
    expect(joined).toHaveTextContent("FLM · St. James's Place · 15 December 2024")
    expect(within(joined).getByRole('link', { name: 'View all in list' })).toHaveAttribute(
      'href',
      '/?region=London&network_change=joined_6m',
    )
    expect(joined).toHaveTextContent('Also 1 on the AR lists outside the map’s scope')
    const left = screen.getByRole('group', { name: /left a network/ })
    expect(left).toHaveTextContent('0 firms left a network in the last 12 months')
    expect(within(left).queryByRole('link')).toBeNull()
  })

  it('hidden without AR lists (the seed) or from an older server', () => {
    const { container } = render(<NetworkChanges changes={{ available: false }} filters={DEFAULT_FILTERS} />)
    expect(container).toBeEmptyDOMElement()
    const old = render(<NetworkChanges changes={undefined} filters={DEFAULT_FILTERS} />)
    expect(old.container).toBeEmptyDOMElement()
  })

  it('the filter goes in and out of the URL and counts as a filter', () => {
    const { filters } = fromSearch('?network_change=left_12m&network_change=bogus')
    expect(filters.network_change).toEqual(['left_12m'])
    expect(activeFilterCount(filters)).toBe(1)
    expect(listSearch('', filters)).toBe('?network_change=left_12m')
  })
})

const firm = (over: Partial<Firm>) => over as Firm

describe('firm page register sections', () => {
  it('people link to their pages with status', () => {
    render(
      <PeopleSection
        firm={firm({
          people: {
            listed: 2, approved: 1, customer_facing: 1, customer_facing_label: 'x', customer_facing_source: null,
            list: [
              { irn: 'EXM05675', name: 'Amelia Scott', status: 'Approved by regulator', customer_facing: true },
              { irn: 'EXM05690', name: 'Amelia Ward', status: 'Regulatory approval no longer required', customer_facing: false },
            ],
          },
        })}
      />,
    )
    const list = screen.getByRole('list', { name: 'People' })
    expect(within(list).getByRole('link', { name: 'Amelia Scott' })).toHaveAttribute('href', '/person/EXM05675')
    expect(list.querySelectorAll('li')[1]).toHaveTextContent('Amelia Ward EXM05690 · Regulatory approval no longer required')
    expect(screen.getByRole('heading', { name: 'People (2)' })).toBeInTheDocument()
  })

  it('network history with dates, current first', () => {
    render(
      <NetworkHistorySection
        firm={firm({
          network_history: [
            { network_frn: '195351', network_name: "St. James's Place", status: 'Current', effective_from: '2015-09-26', effective_to: null, current: true, loaded: true },
            { network_frn: '900099', network_name: 'Gone Network', status: 'Previous', effective_from: '2009-01-01', effective_to: '2014-02-03', current: false, loaded: false },
          ],
        })}
      />,
    )
    const items = screen.getByRole('list', { name: 'Network history' }).querySelectorAll('li')
    expect(items[0]).toHaveTextContent("St. James's Place · current · from 26 September 2015 to now")
    expect(items[1]).toHaveTextContent('Gone Network · previous · from 1 January 2009 to 3 February 2014')
    expect(within(items[1] as HTMLElement).queryByRole('link')).toBeNull()
  })

  it('a disciplinary flag only when the register lists records', () => {
    const none = render(<DisciplinarySection firm={firm({ disciplinary: [] })} />)
    expect(none.container).toBeEmptyDOMElement()
    none.unmount()
    render(<DisciplinarySection firm={firm({ disciplinary: [{ Action: 'Fine' }] })} />)
    expect(screen.getByRole('heading', { name: 'Disciplinary history' })).toBeInTheDocument()
    expect(document.querySelector('.dot-warn')).not.toBeNull()
    expect(document.body).toHaveTextContent('1 record on the FCA Register')
  })

  it('all three hidden on the seed version', () => {
    const seed = firm({ people: null, network_history: [], disciplinary: [] })
    const { container } = render(
      <>
        <PeopleSection firm={seed} />
        <NetworkHistorySection firm={seed} />
        <DisciplinarySection firm={seed} />
      </>,
    )
    expect(container).toBeEmptyDOMElement()
  })
})

describe('people export', () => {
  const meta = (people: number) => (url: string): [number, unknown] =>
    url.startsWith('/api/meta') ? [200, { is_demo: false, people, firms_with_advisers_counted: 0, movements_enabled: false, movements_reason: null, snapshots: 0 }] : [404, {}]

  it('offered once the data has people', async () => {
    withClient(<PeopleExportButton filters={DEFAULT_FILTERS} />, meta(16233))
    expect(await screen.findByRole('button', { name: 'Export people CSV' })).toBeEnabled()
  })

  it('on the seed version (no people): disabled, and says people come from the FCA Register', async () => {
    withClient(<PeopleExportButton filters={DEFAULT_FILTERS} />, meta(0))
    const button = await screen.findByRole('button', { name: 'Export people CSV' })
    expect(button).toBeDisabled()
    expect(button).toHaveAccessibleDescription(NO_PEOPLE)
    expect(screen.getByText(NO_PEOPLE)).toBeVisible()
  })
})
