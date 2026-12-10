/// <reference types="node" />
import { act, fireEvent, render, screen, within } from '@testing-library/react'
import { createRef } from 'react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { SearchResponse, SearchResult } from '../api/types'
import { NO_VIEW, fromSearch, listSearch } from '../filters'
import { titleCase } from '../text'
import { ColumnsMenu } from './ColumnsMenu'
import { ADVISERS_LATER, SortMenu } from './SortMenu'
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
    active_state: 'active',
    match: null,
    network_name: 'Example Network Ltd',
    network_frn: '195351',
    network_link_source: 'seed_frn',
    region: 'South West',
    district: 'Wiltshire',
    phone: '01234 567890',
    advisers: 12,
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
    expect(headers()).toEqual(['Name', 'Location', 'Type', 'Size', 'Postcode', 'Region', 'District', 'Phone', 'Status'])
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
          advisers: 3,
        }),
      ],
      { columns: ALL },
    )
    const tds = [...rows()[0].querySelectorAll('td')].map((td) => td.textContent)
    expect(tds.slice(3, 8)).toEqual(['3 advisers', 'BS32 4UB', 'South West', 'South Gloucestershire', '+44 1454 000000'])
    // The FRN sits under the name and the network in the Type column.
    expect(tds[0]).toBe('11.2 Financial Planning Ltd919991')
    expect(tds[2]).toBe('AR · Sense Network')
    expect(tds).not.toContain('—')
  })

  it('the Size column: "6 advisers" for a firm, "103 firms" over "~311 advisers" for a network, full wording on hover', () => {
    const cell = () => rows()[0].querySelectorAll('td')[3]
    const tip = () => cell().querySelector('.size-cell')!.getAttribute('title')
    const { unmount } = draw([result({ advisers: 12 })], { columns: ['advisers'] })
    expect(cell().textContent).toBe('12 advisers')
    unmount()
    const net = draw(
      [result({ size: { kind: 'network', members: 103, member_advisers: 311, text: '103 member firms', secondary: null } })],
      { columns: ['advisers'] },
    )
    expect(cell().querySelector('.size-main')!.textContent).toBe('103 firms')
    expect(cell().querySelector('.size-sub')).toHaveTextContent('~311 advisers')
    expect(cell().querySelector('.size-sub')).toHaveClass('muted', 'small')
    expect(tip()).toBe('103 member firms · about 311 advisers across members')
    net.unmount()
    const big = draw(
      [result({ size: { kind: 'network', members: 1234, member_advisers: 12345, text: '', secondary: null } })],
      { columns: ['advisers'] },
    )
    expect(cell().textContent).toBe('1,234 firms~12,345 advisers')
    big.unmount()
    // A firm: one line, no "(unconfirmed)" underneath; the source is in the tooltip.
    const cf = draw(
      [result({ size: { kind: 'firm', advisers: 6, source: 'workplace_location (unconfirmed)', source_label: 'unconfirmed', text: '6 advisers' } })],
      { columns: ['advisers'] },
    )
    expect(cell().textContent).toBe('6 advisers')
    expect(cell().querySelector('.size-sub')).toBeNull()
    expect(tip()).toBe('6 advisers (counted from customer-facing people on the FCA Register)')
    const sizeHead = screen.getByRole('columnheader', { name: /Size/ })
    expect(sizeHead).toHaveTextContent(/^Size/)
    expect(sizeHead.querySelector('[title]')?.getAttribute('title') ?? sizeHead.getAttribute('title')).toContain(
      'Counted from people with a customer-facing workplace on the FCA Register.',
    )
    cf.unmount()
    draw([result({ advisers: null })], { columns: ['advisers'] })
    expect(cell().textContent).toBe('—')
    expect(tip()).toBe('Advisers: awaiting FCA Register')
  })

  it.each(OPTIONAL_COLUMNS.filter((c) => c.id !== 'advisers').map((c) => [c.id, c.field] as const))(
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

describe('sorting from the headers', () => {
  const list = (props: Partial<Parameters<typeof ResultsList>[0]>, query: string | null = null) => (
    <ResultsList
      data={{ ...page([result()]), query }}
      nav={createRef<ListNav>()}
      search=""
      onPageStep={() => {}}
      columns={['advisers']}
      hasAdvisers
      {...props}
    />
  )
  const header = (name: RegExp) => screen.getByRole('columnheader', { name })

  it('Name toggles A to Z / Z to A with an arrow; it is the order when not searching', () => {
    const onSort = vi.fn()
    const { rerender } = render(list({ onSort, sort: null }))
    // Browsing with no sort: by name, so Name shows ascending.
    expect(header(/Name/)).toHaveAttribute('aria-sort', 'ascending')
    expect(header(/Name/)).toHaveTextContent('Name▲')
    fireEvent.click(within(header(/Name/)).getByRole('button'))
    expect(onSort).toHaveBeenLastCalledWith('-name')

    rerender(list({ onSort, sort: '-name' }))
    expect(header(/Name/)).toHaveAttribute('aria-sort', 'descending')
    expect(header(/Name/)).toHaveTextContent('Name▼')
    fireEvent.click(within(header(/Name/)).getByRole('button'))
    expect(onSort).toHaveBeenLastCalledWith('name')

    // Searching with no sort: relevance, so no arrow; a click sorts A to Z.
    rerender(list({ onSort, sort: null }, 'ltd'))
    expect(header(/Name/)).toHaveAttribute('aria-sort', 'none')
    fireEvent.click(within(header(/Name/)).getByRole('button'))
    expect(onSort).toHaveBeenLastCalledWith('name')
  })

  it('Advisers toggles high to low / low to high, starting high to low', () => {
    const onSort = vi.fn()
    const { rerender } = render(list({ onSort, sort: null }))
    expect(header(/Size/)).toHaveAttribute('aria-sort', 'none')
    fireEvent.click(within(header(/Size/)).getByRole('button'))
    expect(onSort).toHaveBeenLastCalledWith('advisers_desc')

    rerender(list({ onSort, sort: 'advisers_desc' }))
    expect(header(/Size/)).toHaveAttribute('aria-sort', 'descending')
    expect(header(/Size/)).toHaveTextContent('Size▼')
    expect(header(/Name/)).toHaveAttribute('aria-sort', 'none')
    expect(within(header(/Size/)).getByRole('button')).toHaveAttribute(
      'title',
      'Counted from people with a customer-facing workplace on the FCA Register.\nSort: low to high',
    )
    fireEvent.click(within(header(/Size/)).getByRole('button'))
    expect(onSort).toHaveBeenLastCalledWith('advisers_asc')

    rerender(list({ onSort, sort: 'advisers_asc' }))
    expect(header(/Size/)).toHaveAttribute('aria-sort', 'ascending')
    expect(header(/Size/)).toHaveTextContent('Size▲')
    fireEvent.click(within(header(/Size/)).getByRole('button'))
    expect(onSort).toHaveBeenLastCalledWith('advisers_desc')
  })

  it('Location still cycles A to Z → Z to A → default', () => {
    const onSort = vi.fn()
    const { rerender } = render(list({ onSort, sort: 'town' }))
    fireEvent.click(within(header(/Location/)).getByRole('button'))
    expect(onSort).toHaveBeenLastCalledWith('-town')
    rerender(list({ onSort, sort: '-town' }))
    fireEvent.click(within(header(/Location/)).getByRole('button'))
    expect(onSort).toHaveBeenLastCalledWith(null)
  })

  it('only name, location and advisers sort', () => {
    render(list({ onSort: () => {}, columns: ['advisers', 'region', 'phone'] }))
    const sortable = within(screen.getByRole('grid')).getAllByRole('columnheader').filter((h) => h.querySelector('button'))
    expect(sortable.map((h) => h.textContent?.replace(/[▲▼]/g, ''))).toEqual(['Name', 'Location', 'Size'])
  })
})

describe('Sort by', () => {
  const options = () =>
    screen.getAllByRole('option').map((o) => [o.textContent, (o as HTMLOptionElement).disabled, o.getAttribute('title')])
  const select = () => screen.getByRole('combobox', { name: 'Sort by' })

  it('searching: Relevance is the default; every option on with adviser data', () => {
    const onSort = vi.fn()
    render(<SortMenu q="ltd" sort={null} hasAdvisers onSort={onSort} />)
    expect(select()).toHaveValue('relevance')
    expect(options()).toEqual([
      ['Relevance', false, null],
      ['Name A–Z', false, null],
      ['Size: largest first', false, null],
      ['Size: smallest first', false, null],
    ])
    fireEvent.change(select(), { target: { value: 'advisers_desc' } })
    expect(onSort).toHaveBeenLastCalledWith('advisers_desc')
    fireEvent.change(select(), { target: { value: 'relevance' } })
    expect(onSort).toHaveBeenLastCalledWith(null)
  })

  it('no adviser data: the adviser sorts are disabled with the reason', () => {
    render(<SortMenu q="" sort={null} hasAdvisers={false} onSort={() => {}} />)
    expect(ADVISERS_LATER).toBe('Available once FCA Register data is loaded')
    expect(select()).toHaveValue('name')
    expect(options()).toEqual([
      ['Relevance', true, 'Applies when searching'],
      ['Name A–Z', false, null],
      ['Size: largest first', true, ADVISERS_LATER],
      ['Size: smallest first', true, ADVISERS_LATER],
    ])
  })

  it('a sort set from a header shows as its own option', () => {
    render(<SortMenu q="" sort="-town" hasAdvisers onSort={() => {}} />)
    expect(select()).toHaveValue('-town')
    expect(screen.getByRole('option', { name: 'Location Z–A' })).toBeInTheDocument()
  })
})

describe('Columns menu', () => {
  it('adds columns, changes density and resets', () => {
    const onColumns = vi.fn()
    const onDensity = vi.fn()
    const { rerender } = render(<ColumnsMenu columns={[]} density="comfortable" onColumns={onColumns} onDensity={onDensity} />)
    fireEvent.click(screen.getByRole('button', { name: /Columns/ }))
    const dialog = screen.getByRole('dialog', { name: 'Table columns and density' })
    // No adviser data: Advisers isn't offered.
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

  it('with adviser data: Advisers is offered first and is the default', () => {
    const onColumns = vi.fn()
    render(<ColumnsMenu columns={['advisers']} density="comfortable" onColumns={onColumns} onDensity={() => {}} hasAdvisers />)
    fireEvent.click(screen.getByRole('button', { name: /Columns/ }))
    expect(screen.getAllByRole('checkbox').map((c) => c.closest('label')?.textContent)).toEqual([
      'Size (member firms or advisers)', 'Postcode', 'Region', 'District', 'Phone',
    ])
    expect(screen.getByRole('checkbox', { name: 'Size (member firms or advisers)' })).toBeChecked()
    expect(screen.getByRole('button', { name: 'Reset to default' })).toBeDisabled()
    fireEvent.click(screen.getByRole('checkbox', { name: 'Size (member firms or advisers)' }))
    expect(onColumns).toHaveBeenLastCalledWith([])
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

  it('Advisers shows by default only with adviser data, and never without it', () => {
    expect(effectiveColumns(null, true)).toEqual(['advisers'])
    expect(effectiveColumns(null, false)).toEqual([])
    expect(columnsParam(['advisers'], true)).toBeNull()
    expect(columnsParam([], true)).toBe('')
    // A link from a database with adviser data, opened on one without.
    expect(effectiveColumns('advisers,phone', false)).toEqual(['phone'])
    expect(effectiveColumns('advisers,phone', true)).toEqual(['advisers', 'phone'])
    // Taking Advisers away is remembered.
    saveColumns([], true)
    expect(effectiveColumns(null, true)).toEqual([])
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

describe('Size cell layout', () => {
  it('size lines never wrap or get cut; right-aligned tabular numbers; wide enough for "~12,345 advisers"', async () => {
    const { readFileSync } = await import('node:fs')
    const css = readFileSync(`${process.cwd()}/src/index.css`, 'utf8').replace(/\/\*[\s\S]*?\*\//g, '')
    const rule = (sel: string) => css.match(new RegExp(`(^|\\n)${sel.replace(/[.]/g, '\\.')}\\s*\\{([^}]*)\\}`))?.[2] ?? ''
    expect(rule('.results td.col-advisers')).toMatch(/text-overflow:\s*clip/)
    expect(rule('.size-cell')).toMatch(/white-space:\s*nowrap/)
    expect(rule('.size-cell')).toMatch(/tabular-nums/)
    const col = rule('.col-advisers')
    expect(col).toMatch(/text-align:\s*right/)
    // 16 characters at ~0.55em plus 24px padding fit in 9rem.
    expect(Number(/width:\s*([\d.]+)rem/.exec(col)?.[1])).toBeGreaterThanOrEqual(9)
  })
})
