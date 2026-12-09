import { act, fireEvent, render, screen, within } from '@testing-library/react'
import { createRef } from 'react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { SearchResponse, SearchResult } from '../api/types'
import { NO_VIEW, fromSearch, listSearch } from '../filters'
import { titleCase } from '../text'
import { ColumnsMenu } from './ColumnsMenu'
import {
  COLUMNS_KEY,
  OPTIONAL_COLUMNS,
  DENSITY_KEY,
  columnsParam,
  effectiveColumns,
  parseColumns,
  saveColumns,
  saveDensity,
  storedDensity,
} from './columns'
import { ResultsList } from './ResultsList'
import { SearchBox } from './SearchBox'
import type { ListNav } from './SearchBox'
import { liveStatus } from './statusShort'

function result(over: Partial<SearchResult> = {}): SearchResult {
  return {
    frn: '467720',
    name: '1 FS Limited',
    town: 'pewsey wharf swindon',
    postcode: 'SN9 5AA',
    type: 'Appointed Representative',
    status: 'Appointed Representative',
    is_active: true,
    active: true,
    active_state: 'active',
    match: null,
    network_name: 'Example Network Ltd',
    network_frn: '195351',
    network_link_source: 'seed_frn',
    region: 'South West',
    district: 'Wiltshire',
    phone: '01234 567890',
    ...over,
  }
}

const page = (results: SearchResult[]): SearchResponse => ({
  query: null,
  total: results.length,
  page: 1,
  page_size: 50,
  page_count: 1,
  results,
})

const draw = (results: SearchResult[], props: Partial<Parameters<typeof ResultsList>[0]> = {}) =>
  render(<ResultsList data={page(results)} nav={createRef<ListNav>()} search="" onPageStep={() => {}} {...props} />)

const headers = () => within(screen.getByRole('grid')).getAllByRole('columnheader').map((h) => h.textContent?.replace(/[▲▼]/g, ''))
const rows = () => within(screen.getByRole('grid')).getAllByRole('row').slice(1)

beforeEach(() => localStorage.clear())
afterEach(() => vi.restoreAllMocks())

describe('results table: default columns', () => {
  it('Name (FRN underneath), Location, Type, Status', () => {
    draw([result()])
    expect(headers()).toEqual(['Name', 'Location', 'Type', 'Status'])
    const [row] = rows()
    const name = row.querySelector('td')!
    expect(within(name).getByRole('link', { name: '1 FS Limited' })).toHaveAttribute('href', '/firm/467720')
    expect(within(name).getByText('467720')).toHaveClass('mono', 'muted', 'small')
  })

  const typeCell = (i = 0) => rows()[i].querySelectorAll('td')[2]

  it('Type: "AR · <network>" with the network as a link', () => {
    draw([result()])
    expect(typeCell()).toHaveTextContent(/^AR · Example Network Ltd$/)
    const abbr = typeCell().querySelector('abbr')!
    expect(abbr).toHaveTextContent(/^AR$/)
    expect(abbr).toHaveAttribute('title', 'Appointed representative')
    expect(within(typeCell()).getByRole('link', { name: 'Example Network Ltd' })).toHaveAttribute('href', '/firm/195351')
    expect(within(typeCell()).queryByText('inferred')).toBeNull()
  })

  it('an inferred network link gets a small "inferred" marker', () => {
    draw([result({ network_link_source: 'seed_name_inferred' })])
    expect(within(typeCell()).getByText('inferred')).toHaveAttribute('title', "Inferred from the seed's network name, unconfirmed")
    expect(within(typeCell()).getByRole('link')).toHaveAttribute('title', expect.stringContaining('unconfirmed'))
  })

  it('an AR with no linked network is just "AR"', () => {
    draw([result({ network_name: null, network_frn: null, network_link_source: null })])
    expect(typeCell()).toHaveTextContent(/^AR$/)
    expect(typeCell().querySelector('abbr')).toHaveAttribute('title', 'Appointed representative')
    expect(within(typeCell()).queryByRole('link')).toBeNull()
  })

  it('Type: "DA" for directly authorised, with the full term on hover', () => {
    draw([result({ type: 'Directly authorised', network_name: null, network_frn: null, network_link_source: null })])
    expect(typeCell()).toHaveTextContent(/^DA$/)
    expect(typeCell().querySelector('abbr')).toHaveAttribute('title', 'Directly authorised')
  })

  it('Type: "Network" stays in full', () => {
    draw([result({ type: 'Network', network_name: null, network_frn: null, network_link_source: null })])
    expect(typeCell()).toHaveTextContent(/^Network$/)
    expect(typeCell().querySelector('abbr')).toBeNull()
  })

  it('a muted key under the header explains AR and DA', () => {
    draw([result()])
    const key = screen.getByText('AR = appointed representative · DA = directly authorised')
    expect(key).toHaveClass('muted', 'small')
  })

  it('towns show in title case (display only)', () => {
    draw([result()])
    const town = rows()[0].querySelectorAll('td')[1]
    expect(town).toHaveTextContent(/^Pewsey Wharf Swindon$/)
    expect(town.querySelector('[title]')).toHaveAttribute('title', 'Pewsey Wharf Swindon')
  })

  it('long names and towns are one line, cut with an ellipsis, with the full text in a tooltip', () => {
    const long = 'A Very Long Firm Name Financial Planning And Wealth Management Limited'
    draw([result({ name: long })])
    const link = within(rows()[0]).getByRole('link', { name: long })
    expect(link).toHaveClass('clip')
    expect(link).toHaveAttribute('title', long)
  })

  it.each([
    ['Authorised', 'active', 'Active', 'dot-ok'],
    ['Appointed Representative', 'active', 'Active', 'dot-ok'],
    ['Authorised - applied to cancel', 'active', 'Applied to cancel', 'dot-ok'],
    ['No longer authorised', 'closed', 'Closed', 'dot-off'],
    ['Unknown (not in seed)', 'unknown', 'Unknown', 'dot-warn'],
  ] as const)('status %s → dot + "%s", full text in a tooltip', (status, state, short, tone) => {
    draw([result({ status, active_state: state })])
    const td = rows()[0].querySelectorAll('td')[3]
    const tip = td.querySelector('[title]')!
    expect(tip.querySelector(`.dot.${tone}`)).not.toBeNull()
    expect(tip.querySelector('span:not(.dot):not(.visually-hidden)')).toHaveTextContent(new RegExp(`^${short.replace('.', '\\.')}$`))
    expect(tip).toHaveAttribute('title', status)
  })

  it('a row opens the firm', () => {
    draw([result()])
    expect(rows()[0]).toHaveAttribute('id', 'result-467720')
  })
})

describe('live status labels', () => {
  it('an "Authorised" label with an unknown status reads Unknown', () => {
    expect(liveStatus('Authorised', 'unknown')).toBe('Unknown')
    expect(liveStatus(null, 'active')).toBe('Unknown')
  })
})

describe('title case towns', () => {
  it.each([
    ['pewsey wharf swindon', 'Pewsey Wharf Swindon'],
    ['STOKE-ON-TRENT', 'Stoke-on-Trent'],
    ['newcastle upon tyne', 'Newcastle upon Tyne'],
    ["bishop's stortford", "Bishop's Stortford"],
    ['McLean Town', 'McLean Town'],
    ['the wirral', 'The Wirral'],
  ])('%s → %s', (raw, shown) => expect(titleCase(raw)).toBe(shown))
})

describe('optional columns', () => {
  const ALL = OPTIONAL_COLUMNS.map((c) => c.id)

  it('appear between Type and Status in menu order', () => {
    draw([result()], { columns: ALL })
    expect(headers()).toEqual(['Name', 'Location', 'Type', 'Postcode', 'Region', 'District', 'Phone', 'Status'])
  })

  it('919991 (11.2 Financial Planning Ltd): every optional column has a value', () => {
    // Values as /api/search returns them for this firm (make check asserts
    // the same against the real data).
    draw(
      [
        result({
          frn: '919991',
          name: '11.2 Financial Planning Ltd',
          town: 'Bristol',
          postcode: 'BS32 4UB',
          network_name: 'Sense Network',
          network_frn: '465124',
          region: 'South West',
          district: 'South Gloucestershire',
          phone: '+44 1454 000000',
        }),
      ],
      { columns: ALL },
    )
    const tds = [...rows()[0].querySelectorAll('td')].map((td) => td.textContent)
    expect(tds.slice(3, 7)).toEqual(['BS32 4UB', 'South West', 'South Gloucestershire', '+44 1454 000000'])
    // The FRN sits under the name and the network in the Type column.
    expect(tds[0]).toBe('11.2 Financial Planning Ltd919991')
    expect(tds[2]).toBe('AR · Sense Network')
    expect(tds).not.toContain('—')
  })

  it.each(OPTIONAL_COLUMNS.map((c) => [c.id, c.field] as const))(
    'column %s shows API field %s (and "—" when it is null)',
    (id, field) => {
      const r = result()
      expect(r).toHaveProperty(field)
      const { unmount } = draw([r], { columns: [id] })
      expect(rows()[0].querySelectorAll('td')[3].textContent).toBe(String(r[field]))
      unmount()
      draw([result({ [field]: null })], { columns: [id] })
      expect(rows()[0].querySelectorAll('td')[3]).toHaveTextContent(/^—$/)
    },
  )

  it('missing values show "—" (also from a server without these fields)', () => {
    const old = result()
    delete (old as Partial<SearchResult>).region
    draw([old], { columns: ['region'] })
    expect(rows()[0].querySelectorAll('td')[3]).toHaveTextContent(/^—$/)
  })
})

describe('density', () => {
  it('sets a class on the table', () => {
    draw([result()], { density: 'compact' })
    expect(screen.getByRole('grid')).toHaveClass('results-compact')
  })
})

describe('sorting by name and town', () => {
  it('cycles ascending → descending → default, with aria-sort', () => {
    const onSort = vi.fn()
    const { rerender } = draw([result()], { onSort, sort: null })
    const name = () => screen.getByRole('columnheader', { name: /Name/ })
    expect(name()).toHaveAttribute('aria-sort', 'none')
    fireEvent.click(within(name()).getByRole('button'))
    expect(onSort).toHaveBeenLastCalledWith('name')

    rerender(<ResultsList data={page([result()])} nav={createRef<ListNav>()} search="" onPageStep={() => {}} onSort={onSort} sort="name" />)
    expect(name()).toHaveAttribute('aria-sort', 'ascending')
    fireEvent.click(within(name()).getByRole('button'))
    expect(onSort).toHaveBeenLastCalledWith('-name')

    rerender(<ResultsList data={page([result()])} nav={createRef<ListNav>()} search="" onPageStep={() => {}} onSort={onSort} sort="-name" />)
    expect(name()).toHaveAttribute('aria-sort', 'descending')
    fireEvent.click(within(name()).getByRole('button'))
    expect(onSort).toHaveBeenLastCalledWith(null)
  })

  it('only name and town sort', () => {
    draw([result()], { onSort: () => {}, columns: ['region', 'phone'] })
    const sortable = within(screen.getByRole('grid')).getAllByRole('columnheader').filter((h) => h.querySelector('button'))
    expect(sortable.map((h) => h.textContent)).toEqual(['Name', 'Location'])
  })
})

describe('Columns menu', () => {
  it('adds columns, changes density and resets', () => {
    const onColumns = vi.fn()
    const onDensity = vi.fn()
    const { rerender } = render(<ColumnsMenu columns={[]} density="comfortable" onColumns={onColumns} onDensity={onDensity} />)
    fireEvent.click(screen.getByRole('button', { name: /Columns/ }))
    const dialog = screen.getByRole('dialog', { name: 'Table columns and density' })
    expect(within(dialog).getAllByRole('checkbox').map((c) => c.closest('label')?.textContent)).toEqual([
      'Postcode', 'Region', 'District', 'Phone',
    ])
    expect(within(dialog).getByRole('button', { name: 'Reset to default' })).toBeDisabled()

    fireEvent.click(within(dialog).getByRole('checkbox', { name: 'Region' }))
    expect(onColumns).toHaveBeenLastCalledWith(['region'])
    fireEvent.click(within(dialog).getByRole('radio', { name: 'Compact' }))
    expect(onDensity).toHaveBeenLastCalledWith('compact')

    rerender(<ColumnsMenu columns={['region', 'phone']} density="compact" onColumns={onColumns} onDensity={onDensity} />)
    fireEvent.click(screen.getByRole('checkbox', { name: 'Postcode' }))
    expect(onColumns).toHaveBeenLastCalledWith(['postcode', 'region', 'phone'])
    fireEvent.click(screen.getByRole('button', { name: 'Reset to default' }))
    expect(onColumns).toHaveBeenLastCalledWith([])
    expect(onDensity).toHaveBeenLastCalledWith('comfortable')
  })

  it('Escape closes it', () => {
    render(<ColumnsMenu columns={[]} density="comfortable" onColumns={() => {}} onDensity={() => {}} />)
    fireEvent.click(screen.getByRole('button', { name: /Columns/ }))
    act(() => {
      fireEvent.keyDown(document, { key: 'Escape' })
    })
    expect(screen.queryByRole('dialog')).toBeNull()
  })
})

describe('remembering columns and density', () => {
  it('saves and reads back the choice', () => {
    saveColumns(['phone', 'region'])
    expect(localStorage.getItem(COLUMNS_KEY)).toBe('phone,region')
    expect(effectiveColumns(null)).toEqual(['region', 'phone'])
    saveDensity('compact')
    expect(storedDensity()).toBe('compact')
    saveColumns([])
    saveDensity('comfortable')
    expect(localStorage.getItem(COLUMNS_KEY)).toBeNull()
    expect(localStorage.getItem(DENSITY_KEY)).toBeNull()
  })

  it('the URL wins over the remembered choice (a shared link shows its view)', () => {
    saveColumns(['phone'])
    expect(effectiveColumns('region,district')).toEqual(['region', 'district'])
    expect(effectiveColumns('')).toEqual([])
  })

  it('ignores unknown ids and broken storage', () => {
    expect(parseColumns('bogus,region,region')).toEqual(['region'])
    // Options since removed from the menu are dropped from old links.
    expect(parseColumns('frn,network,website,district')).toEqual(['district'])
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('blocked')
    })
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('blocked')
    })
    expect(() => saveColumns(['phone'])).not.toThrow()
    expect(effectiveColumns(null)).toEqual([])
    expect(storedDensity()).toBe('comfortable')
  })
})

describe('view in the URL', () => {
  it('sort and columns round-trip through the list URL; filters unaffected', () => {
    const view = { sort: '-town', cols: columnsParam(['postcode', 'region']) }
    const url = listSearch('', fromSearch('?region=London').filters, 2, view)
    expect(url).toBe('?region=London&page=2&sort=-town&cols=postcode%2Cregion')
    const back = fromSearch(url)
    expect(back.view).toEqual(view)
    expect(back.filters.region).toEqual(['London'])
    expect(back.page).toBe(2)
  })

  it('default view adds nothing; bad sort values are dropped', () => {
    expect(listSearch('', fromSearch('').filters, 1, NO_VIEW)).toBe('')
    expect(fromSearch('?sort=postcode').view.sort).toBeNull()
    expect(columnsParam([])).toBeNull()
  })
})

describe('"location" wording', () => {
  it('search box placeholder says location', () => {
    render(<SearchBox value="" onSearch={() => {}} nav={createRef<ListNav>()} />)
    expect(screen.getByRole('searchbox', { name: /search/i }).getAttribute('placeholder')).toMatch(
      /^Search firm name, FRN, postcode or location\b/,
    )
  })

  it('the Location column still sorts by town (sort=town in the URL)', () => {
    const onSort = vi.fn()
    draw([result()], { onSort })
    fireEvent.click(within(screen.getByRole('columnheader', { name: /Location/ })).getByRole('button'))
    expect(onSort).toHaveBeenLastCalledWith('town')
  })
})
