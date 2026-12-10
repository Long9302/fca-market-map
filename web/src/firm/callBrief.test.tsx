import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { Contact, Firm, NearbyResponse } from '../api/types'
import { crmLines, crmText, detailsText, summary, telHref } from './brief'
import { FirmDetails } from './FirmDetails'
import { RULES, talkingPoints } from './talkingPointRules'
import { ChipFacet } from '../facets/ChipFacet'
import { fromSearch } from '../filters'
import { servicesText, visibleServices } from '../text'

function contact(over: Partial<Contact> = {}): Contact {
  return { address_type: null, address_lines: null, town: null, postcode: null, phone: null, email: null, website: null, contact_name: null, ...over }
}

/** FRN 919991 as /api/firms/919991 returns it from the real data. */
const F919991: Firm = {
  frn: '919991',
  name: '11.2 Financial Planning Ltd',
  status: 'Appointed Representative',
  status_label: 'Appointed Representative',
  type: 'Appointed Representative',
  seed_network_name: 'Sense Network',
  companies_house_number: null,
  is_network: false,
  is_directly_authorised: false,
  is_active: true,
  active_state: 'active',
  client_facing_count: null,
  client_facing_source: 'none',
  postcode: 'BS32 4UB',
  latitude: 51.541122,
  longitude: -2.567176,
  region: 'South West',
  district: 'South Gloucestershire',
  district_code: 'E06000025',
  has_location: true,
  location_source: 'postcodes_io',
  fca_url: 'https://register.fca.org.uk/s/search?q=919991&type=Companies',
  source: 'gtm_seed',
  last_checked: null,
  contacts: [
    contact({
      address_type: 'seed_unspecified',
      address_lines: '130 Aztec, Aztec West, Bristol BS32 4UB',
      phone: '+44 (0)1454 629 692',
      postcode: 'BS32 4UB',
      town: 'Bristol',
      website: 'https://www.eleven-2.uk',
    }),
  ],
  services: ['ADVISORY', 'CORPORATE_ADVISORY', 'INSURANCE', 'INVESTMENT', 'OTHER', 'RETIREMENT_PLANNING'],
  network: { frn: '465124', name: 'Sense Network', link_source: 'seed_frn', confirmed: true, label: 'network FRN given in the seed', member_count: 61 },
  members: null,
  data_issues: [],
  seed_estimates: { linkedin: null, seed_latitude: null, seed_longitude: null, note: 'Seed note.' },
  advice_focus: 'pure',
  advice_label: 'Pure advice',
}

/** A directly authorised pure advice firm in Bristol. */
const DA: Firm = {
  ...F919991,
  frn: '100001',
  name: 'Harbour Wealth Ltd',
  type: 'Directly authorised',
  status: 'Authorised',
  status_label: 'Authorised',
  is_directly_authorised: true,
  seed_network_name: null,
  network: null,
  services: ['ADVISORY', 'INVESTMENT', 'MORTGAGES', 'OTHER', 'RETIREMENT_PLANNING'],
  contacts: [contact({ town: 'BRISTOL', phone: '0117 496 0000' })],
}

const firm = (over: Partial<Firm> = {}): Firm => ({ ...DA, ...over })

afterEach(() => {
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

describe('summary', () => {
  it('a directly authorised firm: type, business, place (district), services', () => {
    expect(summary(DA)).toBe(
      'Directly authorised, pure advice firm in Bristol (South Gloucestershire), offering investment, retirement planning and mortgages.',
    )
  })

  it('an appointed representative: its network, based in …', () => {
    expect(summary(F919991)).toBe(
      'Appointed representative of Sense Network, based in Bristol (South Gloucestershire), offering investment, retirement planning, insurance and corporate advisory.',
    )
  })

  it('skips whatever is unknown', () => {
    const bare = firm({ contacts: [], district: null, region: null, services: [], advice_focus: null, advice_label: null })
    expect(summary(bare)).toBe('Directly authorised firm.')
    expect(summary({ ...F919991, network: null, seed_network_name: null, contacts: [], district: null, region: null, services: [] })).toBe(
      'Appointed representative.',
    )
    // No town: the district; the district alone when it is the town.
    expect(summary(firm({ contacts: [], services: [] }))).toBe('Directly authorised, pure advice firm in South Gloucestershire.')
    expect(summary(firm({ district: 'Bristol', services: [] }))).toBe('Directly authorised, pure advice firm in Bristol.')
    expect(summary(firm({ contacts: [], district: null, services: [] }))).toBe('Directly authorised, pure advice firm in South West.')
    expect(summary(firm({ advice_focus: 'mixed', advice_label: 'Advice + accountancy and legal', services: ['ACCOUNTANT', 'LEGAL'] }))).toBe(
      'Directly authorised, advice plus accountancy and legal firm in Bristol (South Gloucestershire).',
    )
  })

  it('a seed town listing several places: the first one', () => {
    const several = (town: string, district: string | null) => firm({ contacts: [contact({ town })], district, services: [] })
    expect(summary(several('Edinburgh; Kirkcaldy', 'City of Edinburgh'))).toBe(
      'Directly authorised, pure advice firm in Edinburgh (City of Edinburgh).',
    )
    expect(summary(several('Disley; Stockport', 'Cheshire East'))).toBe('Directly authorised, pure advice firm in Disley (Cheshire East).')
    // The first place is the district: no repeat.
    expect(summary(several('Stockport ; Disley', 'Stockport'))).toBe('Directly authorised, pure advice firm in Stockport.')
    // Nothing before the semicolon: the district.
    expect(summary(several(' ; Kirkcaldy', 'Fife'))).toBe('Directly authorised, pure advice firm in Fife.')
  })

  it('shows under the firm name', () => {
    render(<FirmDetails firm={DA} />)
    const h1 = screen.getByRole('heading', { level: 1 })
    expect(h1.nextElementSibling).toHaveTextContent(/^Directly authorised, pure advice firm in Bristol/)
  })
})

describe('actions', () => {
  const actions = () => screen.getByRole('group', { name: 'Actions' })

  it('Call and Website when the firm has them', () => {
    render(<FirmDetails firm={F919991} />)
    const call = within(actions()).getByRole('link', { name: /^Call/ })
    expect(call).toHaveAttribute('href', 'tel:+441454629692')
    expect(call).toHaveTextContent('Call +44 (0)1454 629 692')
    const site = within(actions()).getByRole('link', { name: / website, opens in a new tab$/ })
    expect(site).toHaveAttribute('href', 'https://www.eleven-2.uk')
    expect(site).toHaveAttribute('target', '_blank')
    expect(site).toHaveAttribute('rel', 'noopener noreferrer')
    expect(site.textContent).not.toMatch(/eleven-2|https?:/)
  })

  it('no Call or Website button without a phone or website; copy buttons always', () => {
    render(<FirmDetails firm={firm({ contacts: [contact({ town: 'Bristol' })] })} />)
    expect(within(actions()).queryByRole('link', { name: /Call/ })).toBeNull()
    expect(within(actions()).queryByRole('link', { name: / website, opens in a new tab$/ })).toBeNull()
    expect(within(actions()).getAllByRole('button').map((b) => b.textContent)).toEqual(['Copy details', 'Copy for CRM'])
  })

  it('a website without a scheme gets https; other schemes are not linked', () => {
    const { unmount } = render(<FirmDetails firm={firm({ contacts: [contact({ website: 'www.example.co.uk' })] })} />)
    expect(within(actions()).getByRole('link', { name: / website, opens in a new tab$/ })).toHaveAttribute('href', 'https://www.example.co.uk')
    unmount()
    render(<FirmDetails firm={firm({ contacts: [contact({ website: 'javascript:alert(1)' })] })} />)
    expect(within(actions()).queryByRole('link', { name: / website, opens in a new tab$/ })).toBeNull()
  })

  it('tel: links keep only digits and a leading +, dropping the (0)', () => {
    expect(telHref('+44 (0)1454 629 692')).toBe('tel:+441454629692')
    expect(telHref('0117 496 0000')).toBe('tel:01174960000')
  })

  it('Copy for CRM for FRN 919991: the expected labelled lines', () => {
    expect(crmLines(F919991)).toEqual([
      'Firm: 11.2 Financial Planning Ltd',
      'FRN: 919991',
      'Type: Appointed Representative',
      'Network: Sense Network (FRN 465124)',
      'Address: 130 Aztec, Aztec West, Bristol BS32 4UB',
      'Postcode: BS32 4UB',
      'Region: South West',
      'District: South Gloucestershire',
      'Phone: +44 (0)1454 629 692',
      'Website: https://www.eleven-2.uk',
      'FCA Register: https://register.fca.org.uk/s/search?q=919991&type=Companies',
    ])
  })

  it('Copy for CRM leaves out empty fields', () => {
    const lines = crmLines(firm({ contacts: [], district: null, network: null }))
    expect(lines.map((l) => l.split(':')[0])).toEqual(['Firm', 'FRN', 'Type', 'Postcode', 'Region', 'FCA Register'])
  })

  it('Copy details: name, phone, website and address as plain lines', () => {
    expect(detailsText(F919991)).toBe(
      ['11.2 Financial Planning Ltd', '+44 (0)1454 629 692', 'https://www.eleven-2.uk', '130 Aztec, Aztec West, Bristol BS32 4UB'].join('\n'),
    )
    expect(detailsText(firm({ contacts: [contact({ address_lines: '1 Quay St', postcode: 'BS1 4XX' })] }))).toBe('Harbour Wealth Ltd\n1 Quay St, BS1 4XX')
  })

  it('copies with the clipboard and says "Copied"', async () => {
    const writeText = vi.fn(async () => {})
    vi.stubGlobal('navigator', { ...navigator, clipboard: { writeText } })
    render(<FirmDetails firm={F919991} />)
    fireEvent.click(within(actions()).getByRole('button', { name: 'Copy for CRM' }))
    await waitFor(() => expect(within(actions()).getByText('Copied')).toBeInTheDocument())
    expect(writeText).toHaveBeenCalledWith(crmText(F919991))
    fireEvent.click(within(actions()).getByRole('button', { name: 'Copy details' }))
    await waitFor(() => expect(writeText).toHaveBeenLastCalledWith(detailsText(F919991)))
  })

  it('without the clipboard: the copy command, else the text selected in a box', async () => {
    vi.stubGlobal('navigator', { ...navigator, clipboard: undefined })
    const exec = vi.fn(() => true)
    Object.defineProperty(document, 'execCommand', { value: exec, configurable: true })
    render(<FirmDetails firm={F919991} />)
    fireEvent.click(within(actions()).getByRole('button', { name: 'Copy details' }))
    await waitFor(() => expect(within(actions()).getByText('Copied')).toBeInTheDocument())
    expect(exec).toHaveBeenCalledWith('copy')

    exec.mockReturnValue(false)
    fireEvent.click(within(actions()).getByRole('button', { name: 'Copy for CRM' }))
    const box = await within(actions()).findByRole('textbox', { name: 'Copy for CRM: select all and copy' })
    expect((box as HTMLTextAreaElement).value).toBe(crmText(F919991))
    expect(box).toHaveFocus()
  })
})

describe('talking points', () => {
  const ids = (f: Firm) => talkingPoints(f).map((p) => p.id)
  const point = (f: Firm, id: string) => talkingPoints(f).find((p) => p.id === id)

  it('mortgages', () => {
    expect(point(firm({ services: ['MORTGAGES'] }), 'mortgages')).toEqual({
      id: 'mortgages',
      fact: 'Offers mortgages',
      say: 'Mention the mortgage advice workflow.',
    })
    expect(point(firm({ services: ['INVESTMENT'] }), 'mortgages')).toBeUndefined()
  })

  it('insurance / protection', () => {
    expect(point(firm({ services: ['INSURANCE'] }), 'protection')).toMatchObject({ fact: 'Offers insurance / protection', say: 'Mention protection.' })
    expect(point(firm({ services: [] }), 'protection')).toBeUndefined()
  })

  it('corporate advisory', () => {
    expect(point(firm({ services: ['CORPORATE_ADVISORY'] }), 'corporate')).toMatchObject({
      fact: 'Offers corporate advisory',
      say: 'Mention workplace pensions and employee benefits.',
    })
    expect(point(firm({ services: [] }), 'corporate')).toBeUndefined()
  })

  it('appointed representative', () => {
    expect(point(F919991, 'ar')).toMatchObject({
      fact: 'Appointed representative of Sense Network',
      say: 'Ask whether the network chooses their software.',
    })
    expect(point({ ...F919991, network: null }, 'ar')?.fact).toBe('Appointed representative')
    expect(point(DA, 'ar')).toBeUndefined()
  })

  it('directly authorised', () => {
    expect(point(DA, 'da')).toMatchObject({ fact: 'Directly authorised', say: 'The firm chooses its own software.' })
    expect(point(F919991, 'da')).toBeUndefined()
    expect(point(firm({ is_network: true }), 'da')).toBeUndefined()
  })

  it('advice plus other businesses (only when the advice focus is known)', () => {
    expect(point(firm({ advice_focus: 'mixed', advice_label: 'Advice + accountancy and legal' }), 'mixed')).toMatchObject({
      fact: 'Advice + accountancy and legal',
      say: 'Advice is one part of the business; ask who decides on software.',
    })
    expect(point(firm({ advice_focus: 'pure' }), 'mixed')).toBeUndefined()
    expect(point(firm({ advice_focus: undefined }), 'mixed')).toBeUndefined()
  })

  it('applies in rule order, each with its fact; none without facts', () => {
    expect(ids(F919991)).toEqual(['protection', 'corporate', 'ar'])
    expect(ids(firm({ type: null, services: [], advice_focus: null }))).toEqual([])
    expect(RULES.map((r) => r.id)).toEqual(['mortgages', 'protection', 'corporate', 'ar', 'da', 'mixed'])
  })

  it('shown with the fact next to each', () => {
    render(<FirmDetails firm={F919991} />)
    const items = within(screen.getByRole('list', { name: 'Talking points' })).getAllByRole('listitem')
    expect(items.map((li) => li.textContent)).toEqual([
      'Mention protection. (Offers insurance / protection)',
      'Mention workplace pensions and employee benefits. (Offers corporate advisory)',
      'Ask whether the network chooses their software. (Appointed representative of Sense Network)',
    ])
  })

  it('no section when no rule applies', () => {
    render(<FirmDetails firm={firm({ type: null, services: [], advice_focus: null })} />)
    expect(screen.queryByRole('heading', { name: 'Talking points' })).toBeNull()
  })
})

describe('nearby', () => {
  const NEAR: NearbyResponse = {
    frn: '919991',
    has_location: true,
    radius_miles: 10,
    limit: 5,
    nearby: [
      { frn: '200001', name: 'Aztec Advice', town: 'BRISTOL', type: 'Directly authorised', distance_miles: 0.2 },
      { frn: '200002', name: 'Severn Planning', town: 'Thornbury', type: 'Appointed Representative', distance_miles: 3.5 },
      { frn: '200003', name: 'Clifton Wealth', town: null, type: 'Directly authorised', distance_miles: 7 },
    ],
    network: {
      frn: '465124',
      name: 'Sense Network',
      members: [{ frn: '200002', name: 'Severn Planning', town: 'Thornbury', type: 'Appointed Representative', distance_miles: 3.5 }],
    },
  }

  function draw(f: Firm, data: NearbyResponse = NEAR) {
    const fetch = vi.fn(async () => Response.json(data))
    vi.stubGlobal('fetch', fetch)
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    render(
      <QueryClientProvider client={client}>
        <FirmDetails firm={f} nearby />
      </QueryClientProvider>,
    )
    return fetch
  }

  it('nearest first with miles, each linking to its firm; the network members too', async () => {
    const fetch = draw(F919991)
    const list = await screen.findByRole('list', { name: 'Firms within 10 miles' })
    const items = within(list).getAllByRole('listitem')
    expect(items.map((li) => li.textContent)).toEqual([
      'Aztec Advice · Bristol0.2 mi',
      'Severn Planning · Thornbury3.5 mi',
      'Clifton Wealth7 mi',
    ])
    expect(within(items[0]).getByRole('link', { name: 'Aztec Advice' })).toHaveAttribute('href', '/firm/200001')
    const members = screen.getByRole('list', { name: 'Sense Network members nearby' })
    expect(within(members).getByRole('link', { name: 'Severn Planning' })).toHaveAttribute('href', '/firm/200002')
    expect(fetch).toHaveBeenCalledWith('/api/firms/919991/nearby', expect.anything())
  })

  it('says so when nothing is nearby', async () => {
    draw(DA, { ...NEAR, nearby: [], network: null })
    expect(await screen.findByText('No other firms within 10 miles.')).toBeInTheDocument()
    expect(screen.queryByText(/members nearby/)).toBeNull()
  })

  it('no Nearby section (and no request) without a location', () => {
    const fetch = draw(firm({ has_location: false, latitude: null, longitude: null }))
    expect(screen.queryByRole('heading', { name: 'Nearby' })).toBeNull()
    expect(fetch).not.toHaveBeenCalled()
  })
})

describe('the Other service is hidden', () => {
  const servicesRow = () => screen.getByText('Services').closest('div')!.parentElement!

  it('is left out of the Services list, the summary and talking points', () => {
    render(<FirmDetails firm={DA} />)
    expect(screen.getByText('Advisory · Investment · Mortgages · Retirement planning')).toBeInTheDocument()
    expect(document.body.textContent).not.toMatch(/\bOther\b/)
    expect(summary(DA)).not.toMatch(/\bother\b/i)
    expect(talkingPoints(DA).map((p) => p.fact).join(' ')).not.toMatch(/\bOther\b/)
  })

  it('"Not specified" when Other is the only service; nothing listed when there are none', () => {
    const { unmount } = render(<FirmDetails firm={firm({ services: ['OTHER'] })} />)
    expect(screen.getByText('Not specified')).toBeInTheDocument()
    unmount()
    render(<FirmDetails firm={firm({ services: [] })} />)
    expect(screen.queryByText('Not specified')).toBeNull()
    expect(servicesRow()).toBeTruthy()
  })
})

describe('Other in filters', () => {
  it('an old link\'s service=OTHER is ignored; other services stay', () => {
    expect(fromSearch('?service=OTHER').filters.service).toEqual([])
    expect(fromSearch('?service=OTHER&service=MORTGAGES').filters.service).toEqual(['MORTGAGES'])
  })

  it('the Service chips never offer Other', () => {
    render(<ChipFacet title="Service" options={['ADVISORY', 'OTHER', 'MORTGAGES']} counts={{ ADVISORY: 3, OTHER: 9, MORTGAGES: 1 }} selected={[]} onChange={() => {}} />)
    expect(screen.getAllByRole('button', { pressed: false }).map((b) => b.textContent)).toEqual(['Advisory3', 'Mortgages1'])
  })

  it('helpers', () => {
    expect(visibleServices(['ADVISORY', 'OTHER'])).toEqual(['ADVISORY'])
    expect(servicesText(['OTHER'])).toBe('Not specified')
    expect(servicesText([])).toBe('')
    expect(servicesText(['OTHER', 'INVESTMENT'])).toBe('Investment')
  })
})
