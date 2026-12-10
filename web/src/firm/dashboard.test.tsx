import { render, screen, within } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import type { Contact, Firm } from '../api/types'
import { StatusDot } from '../components/StatusDot'
import { serviceLabel } from '../text'
import { FirmDetails } from './FirmDetails'
import { IssuesSection } from './IssuesSection'

function contact(over: Partial<Contact> = {}): Contact {
  return { address_type: null, address_lines: null, town: null, postcode: null, phone: null, email: null, website: null, contact_name: null, ...over }
}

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
      seed_latitude: null,
      seed_longitude: null,
      note: 'Seed note.',
    },
    ...over,
  }
}

/** The row (label + value) with this label. */
function row(label: string) {
  const dt = screen.getByText(label, { selector: 'dt' })
  return dt.parentElement as HTMLElement
}
/** Just the value of that row. */
const value = (label: string) => row(label).querySelector('dd') as HTMLElement

const NOT_COLLECTED = 'From the FCA Register, not yet collected'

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

describe('firm page header', () => {
  it('names the network an appointed representative belongs to, then town and region', () => {
    render(<FirmDetails firm={firm({ contacts: [contact({ town: 'Leeds' })] })} />)
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('1 FS Limited')
    const summary = screen.getByRole('heading', { level: 1 }).nextElementSibling as HTMLElement
    expect(summary).toHaveTextContent('Appointed representative of Example Network Ltd · Leeds, London')
    expect(within(summary).getByRole('link', { name: 'Example Network Ltd' })).toHaveAttribute('href', '/firm/195351')
    expect(summary.querySelector('.dot-ok')).not.toBeNull()
    expect(screen.getByText('FRN 467720')).toHaveClass('mono', 'muted', 'small')
  })

  it('shows the status instead when there is no network', () => {
    render(<FirmDetails firm={firm({ network: null, type: 'Directly authorised', status_label: 'Authorised' })} />)
    const summary = screen.getByRole('heading', { level: 1 }).nextElementSibling as HTMLElement
    expect(summary).toHaveTextContent(/^Authorised · London$/)
  })

  it('a network stub shows its unknown status with an amber dot', () => {
    render(
      <FirmDetails
        firm={firm({ active_state: 'unknown', is_active: null, is_network: true, type: 'Network', network: null, status_label: 'Unknown (not in seed)', source: 'gtm_seed_network' })}
      />,
    )
    const summary = screen.getByRole('heading', { level: 1 }).nextElementSibling as HTMLElement
    expect(summary).toHaveTextContent('Unknown (not in seed)')
    expect(summary.querySelector('.dot-warn')).not.toBeNull()
  })
})

describe('firm page as a single list', () => {
  it('has no panels, boxes or tiles', () => {
    const { container } = render(<FirmDetails firm={firm()} />)
    expect(container.querySelector('.panel, .panels, .tile, .tiles')).toBeNull()
  })

  it('sections come in order: Sales snapshot, Contact, Location, Business, Seed data', () => {
    render(<FirmDetails firm={firm()} />)
    expect(screen.getAllByRole('heading', { level: 2 }).map((h) => h.textContent)).toEqual([
      'Sales snapshot',
      'Contact',
      'Location',
      'Business',
      'Seed data · may be wrong',
    ])
  })

  it('every row is a label and a value', () => {
    render(<FirmDetails firm={firm()} />)
    const labels = screen.getAllByRole('term').map((t) => t.textContent)
    expect(labels).toEqual([
      'Advisers', 'Who decides', 'Business', 'Reachability',
      'Phone', 'Website', 'Address',
      'Region', 'District', 'On map',
      'Type', 'Network', 'Services', 'Client-facing count', 'People and roles', 'Permissions',
      'LinkedIn',
    ])
  })

  it('has no Email row, even when the seed has an email', () => {
    render(<FirmDetails firm={firm({ contacts: [contact({ email: 'hello@example.com' })] })} />)
    expect(screen.queryByText('Email')).toBeNull()
    expect(screen.queryByText('hello@example.com')).toBeNull()
    expect(document.querySelector('a[href^="mailto:"]')).toBeNull()
  })

  it('location shows region, district and map coordinates', () => {
    render(<FirmDetails firm={firm()} />)
    expect(value('Region')).toHaveTextContent('London')
    expect(value('District')).toHaveTextContent('Westminster')
    expect(value('On map')).toHaveTextContent(/^Yes51\.5000, -0\.1000$/)
    // Coordinates in their own element: spaced from "Yes" by CSS margin,
    // small muted monospace, and never split across lines.
    const coords = within(value('On map')).getByText('51.5000, -0.1000')
    expect(coords).toHaveClass('sheet-coords', 'muted', 'mono', 'small')
  })

  it('not on the map says so with an amber dot', () => {
    render(<FirmDetails firm={firm({ has_location: false, region: null, district: null, latitude: null, longitude: null })} />)
    expect(value('Region')).toHaveTextContent(/^Not known$/)
    expect(value('District')).toHaveTextContent(/^Not known$/)
    expect(value('On map')).toHaveTextContent('Not on map')
    expect(value('On map').querySelector('.dot-warn')).not.toBeNull()
  })

  it('values from the FCA Register say they are not yet collected, in muted text', () => {
    render(<FirmDetails firm={firm()} />)
    for (const label of ['Client-facing count', 'People and roles', 'Permissions']) {
      expect(value(label)).toHaveTextContent(new RegExp(`^${NOT_COLLECTED}$`))
      expect(value(label).firstElementChild).toHaveClass('muted')
    }
  })

  it('unknown seed values say "Not known"', () => {
    render(<FirmDetails firm={firm({ seed_estimates: null, services: [] })} />)
    for (const label of ['Phone', 'Website', 'Address', 'Services', 'LinkedIn']) {
      expect(value(label)).toHaveTextContent(/^Not known$/)
    }
  })

  it('never shows the seed headcount or year founded; keeps LinkedIn and its caveat', () => {
    render(<FirmDetails firm={firm()} />)
    expect(screen.queryByText(/headcount|year founded|staff|founded/i)).toBeNull()
    expect(screen.getByRole('heading', { name: 'Seed data · may be wrong' })).toBeInTheDocument()
    expect(screen.getByText(/may belong to a different company/)).toBeInTheDocument()
  })

  it('network links to the network with its member count', () => {
    render(<FirmDetails firm={firm({ network: { ...firm().network!, member_count: 832 } })} />)
    expect(within(value('Network')).getByRole('link', { name: 'Example Network Ltd' })).toHaveAttribute('href', '/firm/195351')
    expect(value('Network')).toHaveTextContent('Example Network Ltd · 832 members')
  })

  it('an unconfirmed network says so in words next to an amber dot', () => {
    render(
      <FirmDetails
        firm={firm({
          network: { frn: '195351', name: 'Example Network Ltd', link_source: 'seed_name_inferred', confirmed: false, label: 'inferred from name, unconfirmed' },
        })}
      />,
    )
    expect(value('Network')).toHaveTextContent('inferred from name, unconfirmed')
    expect(value('Network').querySelector('.dot-warn')).not.toBeNull()
  })

  it('a network firm shows its member count', () => {
    render(<FirmDetails firm={firm({ is_network: true, network: null, type: 'Network', members: { count: 2, list: [] } })} />)
    expect(value('Network')).toHaveTextContent('Is a network · 2 members in the seed')
  })

  it('no network recorded', () => {
    render(<FirmDetails firm={firm({ network: null })} />)
    expect(value('Network')).toHaveTextContent(/^None recorded$/)
  })

  it('links to the FCA Register at the bottom, in a new tab', () => {
    render(<FirmDetails firm={firm()} />)
    const link = screen.getByRole('link', { name: /View on FCA Register/ })
    expect(link).toHaveAttribute('href', expect.stringContaining('467720'))
    expect(link).toHaveAttribute('target', '_blank')
    expect(link).toHaveAttribute('rel', 'noopener noreferrer')
  })
})

describe('services', () => {
  it('are plain sentence-case text separated by " · "', () => {
    render(<FirmDetails firm={firm({ services: ['INVESTMENT', 'RETIREMENT_PLANNING'] })} />)
    expect(value('Services')).toHaveTextContent(/^Investment · Retirement planning$/)
    expect(value('Services').querySelector('li, .chip, .badge')).toBeNull()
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
    expect(screen.getByRole('heading', { name: 'Data issues' })).toBeInTheDocument()
    const items = screen.getAllByRole('listitem')
    expect(items).toHaveLength(2)
    for (const li of items) expect(li.querySelector('.dot-warn')).not.toBeNull()
    expect(items[0]).toHaveTextContent('The seed\'s postcode “XX1” is not a valid UK postcode.')
  })

  it('when there are none: one muted line and no section', () => {
    render(<IssuesSection issues={[]} />)
    expect(screen.getByText('No data issues for this firm')).toHaveClass('muted')
    expect(screen.queryByRole('heading')).toBeNull()
  })
})

describe('sales snapshot', () => {
  const snap = () => screen.getByRole('heading', { name: 'Sales snapshot' }).closest('section') as HTMLElement
  const val = (label: string) => within(snap()).getByText(label, { selector: 'dt' }).parentElement!.querySelector('dd')!

  it('AR on the real data: advisers awaiting FCA, buys through its network, no size row', () => {
    render(<FirmDetails firm={firm({ advisers: { count: null, source: 'awaiting_fca_register', list: [] } })} />)
    expect(val('Advisers')).toHaveTextContent('Awaiting FCA Register')
    expect(val('Who decides')).toHaveTextContent('Buys through Example Network Ltd')
    expect(within(val('Who decides')).getByRole('link')).toHaveAttribute('href', '/firm/195351')
    expect(within(snap()).queryByText('Size')).toBeNull()
    expect(within(snap()).queryByText('Adviser names')).toBeNull()
    // Network stubs (and older servers) have no advice focus.
    expect(val('Business')).toHaveTextContent('Not known')
  })

  it.each(['Pure advice', 'Advice + legal', 'Advice + accountancy and legal', 'Advice + software'])(
    'Business shows the label: %s',
    (label) => {
      render(<FirmDetails firm={firm({ advice_focus: label === 'Pure advice' ? 'pure' : 'mixed', advice_label: label })} />)
      expect(val('Business')).toHaveTextContent(new RegExp(`^${label.replace('+', '\\+')}$`))
    },
  )

  it('DA: decides for itself, its business, reachability ticks; no other lines of business row', () => {
    render(
      <FirmDetails
        firm={firm({
          type: 'Directly authorised',
          is_directly_authorised: true,
          network: null,
          services: ['ADVISORY', 'ACCOUNTANT', 'LEGAL', 'CORPORATE_ADVISORY'],
          advice_focus: 'mixed',
          advice_label: 'Advice + accountancy and legal',
          contacts: [contact({ phone: '0113 496 0000' })],
          seed_estimates: { linkedin: 'https://www.linkedin.com/company/x', seed_latitude: null, seed_longitude: null, note: '' },
        })}
      />,
    )
    expect(val('Who decides')).toHaveTextContent(/^Decides for itself$/)
    expect(val('Business')).toHaveTextContent(/^Advice \+ accountancy and legal$/)
    expect(within(snap()).queryByText(/lines of business/i)).toBeNull()
    // The Services list in Business still shows every service.
    const business = screen.getByRole('heading', { name: 'Business' }).closest('section') as HTMLElement
    expect(within(business).getByText('Services', { selector: 'dt' }).parentElement!.querySelector('dd')).toHaveTextContent(/accountan/i)
    expect(val('Reachability')).toHaveTextContent('✓ Phone: yes✗ Website: no✓ LinkedIn: yes')
  })

  it('demo: counts and lists the advisers by name and role', () => {
    render(
      <FirmDetails
        firm={firm({
          is_demo: true,
          advisers: {
            count: 2,
            source: 'counted_from_roles',
            list: [
              { irn: 'DEMO0001', name: 'Ada Example', roles: ['CF30 Customer'] },
              { irn: 'DEMO0002', name: null, roles: ['CF30 Customer', 'SMF16 Compliance Oversight'] },
            ],
          },
        })}
      />,
    )
    expect(val('Advisers')).toHaveTextContent('2 advisers (client-facing, FCA Register)')
    const list = within(snap()).getByRole('list', { name: 'Advisers' })
    expect([...list.querySelectorAll('li')].map((li) => li.textContent)).toEqual([
      'Ada Example · CF30 Customer',
      'DEMO0002 · CF30 Customer, SMF16 Compliance Oversight',
    ])
  })
})
