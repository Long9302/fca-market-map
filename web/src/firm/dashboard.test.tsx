import { render, screen, within } from '@testing-library/react'
import { createRef } from 'react'
import { describe, expect, it } from 'vitest'
import type { Firm, SearchResponse } from '../api/types'
import { ResultsList } from '../components/ResultsList'
import type { ListNav } from '../components/SearchBox'
import { StatusDot } from '../components/StatusDot'
import { serviceLabel } from '../text'
import { FirmTiles } from './FirmTiles'
import { IssuesSection } from './IssuesSection'
import { ServicesSection } from './ServicesSection'

function firm(over: Partial<Firm> = {}): Firm {
  return {
    frn: '467720',
    name: '1 FS Limited',
    status: 'Appointed Representative',
    status_label: 'Appointed Representative',
    type: 'Appointed Representative',
    seed_network_name: null,
    companies_house_number: null,
    is_network: false,
    is_directly_authorised: false,
    is_active: true,
    active: true,
    active_state: 'active',
    client_facing_count: null,
    client_facing_source: 'awaiting_fca_register',
    postcode: 'AB1 2CD',
    latitude: 51.5,
    longitude: -0.1,
    region: 'London',
    district: 'Westminster',
    district_code: 'E09000033',
    has_location: true,
    location_source: 'postcode',
    fca_url: null,
    source: 'gtm_seed',
    last_checked: null,
    contacts: [],
    services: [],
    network: { frn: '195351', name: 'Example Network Ltd', link_source: 'seed_frn', confirmed: true, label: 'network FRN given in the seed' },
    members: null,
    data_issues: [],
    seed_estimates: {
      linkedin: null,
      year_founded: null,
      employee_count_estimate: 12,
      seed_latitude: null,
      seed_longitude: null,
      note: 'Seed note.',
    },
    ...over,
  }
}

/** The tile's value and note text, by its label. */
function tile(label: string) {
  const dt = screen.getByText(label, { selector: 'dt' })
  return dt.parentElement as HTMLElement
}

describe('serviceLabel', () => {
  it.each([
    ['RETIREMENT_PLANNING', 'Retirement planning'],
    ['INVESTMENT', 'Investment'],
    ['CORPORATE_ADVISORY', 'Corporate advisory'],
  ])('%s → %s', (code, text) => expect(serviceLabel(code)).toBe(text))
})

describe('status dot', () => {
  it.each([
    ['active', 'Authorised', 'Authorised', 'dot-ok'],
    ['closed', null, 'Closed', 'dot-off'],
    ['unknown', null, 'Status unknown', 'dot-warn'],
    ['unknown', 'Authorised', 'Authorised (status unknown)', 'dot-warn'],
    ['unknown', 'Unknown (not in seed)', 'Unknown (not in seed)', 'dot-warn'],
  ] as const)('%s / %s reads "%s" with a %s dot', (state, label, text, tone) => {
    const { container } = render(<StatusDot label={label} state={state} />)
    expect(container.textContent).toBe(text)
    const dot = container.querySelector('.dot')
    expect(dot).toHaveClass(tone)
    // Decorative: the words carry the meaning.
    expect(dot).toHaveAttribute('aria-hidden', 'true')
    expect(dot).toBeEmptyDOMElement()
  })
})

describe('firm stat tiles', () => {
  it('shows status, type, region and the network as a link', () => {
    render(<FirmTiles firm={firm()} />)
    expect(tile('Status')).toHaveTextContent('Appointed Representative')
    expect(tile('Status').querySelector('.dot-ok')).not.toBeNull()
    expect(tile('Type')).toHaveTextContent('Appointed Representative')
    expect(tile('Region')).toHaveTextContent('London')
    const link = within(tile('Network')).getByRole('link', { name: 'Example Network Ltd' })
    expect(link).toHaveAttribute('href', '/firm/195351')
  })

  it('client-facing count is a dash awaiting the FCA Register', () => {
    render(<FirmTiles firm={firm()} />)
    expect(tile('Client-facing count')).toHaveTextContent(/^Client-facing count—awaiting FCA Register$/)
  })

  it('headcount is labelled as a seed estimate, not client-facing', () => {
    render(<FirmTiles firm={firm()} />)
    expect(tile('Headcount (estimate)')).toHaveTextContent('12')
    expect(tile('Headcount (estimate)')).toHaveTextContent('Seed estimate, not a client-facing count')
  })

  it('an unconfirmed network says so in words next to an amber dot', () => {
    render(
      <FirmTiles
        firm={firm({
          network: { frn: '195351', name: 'Example Network Ltd', link_source: 'seed_name_inferred', confirmed: false, label: 'inferred from name, unconfirmed' },
        })}
      />,
    )
    expect(tile('Network')).toHaveTextContent('inferred from name, unconfirmed')
    expect(tile('Network').querySelector('.dot-warn')).not.toBeNull()
  })

  it('no network and not on the map', () => {
    render(<FirmTiles firm={firm({ network: null, has_location: false, region: null })} />)
    expect(tile('Network')).toHaveTextContent('No network recorded')
    expect(tile('Region')).toHaveTextContent('—Not on map')
  })
})

describe('services', () => {
  it('are plain sentence-case text separated by " · "', () => {
    const { container } = render(<ServicesSection services={['INVESTMENT', 'RETIREMENT_PLANNING']} />)
    expect(screen.getByText('Investment · Retirement planning')).toBeInTheDocument()
    expect(container.querySelector('li, .chip, .badge')).toBeNull()
  })
})

describe('data issues', () => {
  it('are a plain list with an amber dot per item', () => {
    render(
      <IssuesSection
        issues={[
          { issue: 'invalid_postcode', detail: 'XX1' },
          { issue: 'multiple_postcodes', detail: 'AB1 2CD, EF3 4GH' },
        ]}
      />,
    )
    const items = screen.getAllByRole('listitem')
    expect(items).toHaveLength(2)
    for (const li of items) expect(li.querySelector('.dot-warn')).not.toBeNull()
    expect(items[0]).toHaveTextContent('The seed\'s postcode “XX1” is not a valid UK postcode.')
  })

  it('says when there are none', () => {
    render(<IssuesSection issues={[]} />)
    expect(screen.getByText('No data issues recorded for this firm.')).toBeInTheDocument()
  })
})

describe('results table', () => {
  const data: SearchResponse = {
    query: null,
    total: 2,
    page: 1,
    page_size: 50,
    page_count: 1,
    results: [
      { frn: '467720', name: '1 FS Limited', town: 'Leeds', postcode: 'LS1 1AA', type: 'Appointed Representative', status: 'Appointed Representative', is_active: true, active: true, active_state: 'active', match: null },
      { frn: '100001', name: 'Closed Co', town: null, postcode: null, type: 'Directly authorised', status: null, is_active: false, active: false, active_state: 'closed', match: null },
    ],
  }

  it('has a header row and one row per firm with a status dot and text', () => {
    render(<ResultsList data={data} nav={createRef<ListNav>()} search="" onPageStep={() => {}} />)
    const table = screen.getByRole('grid', { name: 'Search results' })
    const headers = within(table).getAllByRole('columnheader').map((h) => h.textContent)
    expect(headers).toEqual(['Name', 'FRN', 'Town', 'Postcode', 'Type', 'Status'])
    const rows = within(table).getAllByRole('row').slice(1)
    expect(rows).toHaveLength(2)
    expect(rows[0]).toHaveTextContent('1 FS Limited467720LeedsLS1 1AAAppointed RepresentativeAppointed Representative')
    expect(within(rows[0]).getByRole('link', { name: '1 FS Limited' })).toHaveAttribute('href', '/firm/467720')
    expect(rows[1].querySelector('.dot-off')).not.toBeNull()
    expect(rows[1]).toHaveTextContent('Closed')
  })
})
