import { render, screen, within } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import type { Firm, FirmObsidian, ObsidianMeta } from './api/types'
import { FirmHeader } from './firm/FirmHeader'
import { fromSearch, toParams } from './filters'
import { UNKNOWN_WARNING, firmStripLines, obsidianSource, shortStatus, staleText } from './obsidian'

const OK: ObsidianMeta = { state: 'ok', source: 'mock', is_mock: true, as_of: '2026-12-10T13:59:52Z', error: null }
const STALE: ObsidianMeta = { ...OK, state: 'stale', as_of: '2026-12-01T09:00:00Z', error: 'no answer from Metabase (is the server running?)' }
const row = (over: Partial<FirmObsidian> = {}): FirmObsidian => ({
  status: 'CUSTOMER',
  firm_count: 1,
  active_adviser_count: 4,
  first_signed_up: '2025-03-14',
  network: null,
  network_coverage: null,
  nearby_customers: null,
  ...over,
})

describe('Obsidian source and stale text', () => {
  it('names the source and fetch date', () => {
    expect(obsidianSource(OK)).toBe('Metabase mock, fetched 10 Dec')
    expect(obsidianSource({ ...OK, source: 'metabase', is_mock: false })).toBe('Metabase, fetched 10 Dec')
    expect(obsidianSource({ ...OK, source: 'file', is_mock: false })).toBe('Metabase export, fetched 10 Dec')
    expect(obsidianSource(STALE)).toBe('Metabase mock, fetched 1 Dec (latest update failed)')
    for (const state of ['unknown', 'off'] as const) expect(obsidianSource({ ...OK, state })).toBeNull()
    expect(obsidianSource(undefined)).toBeNull()
  })

  it('stale: as of the original fetch date, with the reason', () => {
    expect(staleText(STALE)).toBe('Obsidian status as of 1 December 2026. Latest update failed: no answer from Metabase (is the server running?)')
    for (const state of ['ok', 'unknown', 'off'] as const) expect(staleText({ ...STALE, state })).toBeNull()
    expect(UNKNOWN_WARNING).toBe("Obsidian customers couldn't be loaded; customers may appear in this list.")
  })
})

describe('firm strip lines', () => {
  it('customer, with the upsell only when the register counts more advisers', () => {
    expect(firmStripLines(row(), 9)).toEqual([
      'Obsidian customer since 14 March 2025 · 4 active advisers on Obsidian',
      'Uses Obsidian for 4 of 9 advisers',
    ])
    expect(firmStripLines(row(), 4)).toEqual(['Obsidian customer since 14 March 2025 · 4 active advisers on Obsidian'])
    expect(firmStripLines(row(), null)).toHaveLength(1)
    expect(firmStripLines(row({ active_adviser_count: 1 }), null)[0]).toBe(
      'Obsidian customer since 14 March 2025 · 1 active adviser on Obsidian',
    )
  })

  it('signing up, former, and nothing for not a customer or unknown', () => {
    expect(firmStripLines(row({ status: 'SIGNING_UP', active_adviser_count: 0 }), 5)).toEqual(['Signing up'])
    expect(firmStripLines(row({ status: 'FORMER', active_adviser_count: 0 }), 5)).toEqual(['Former customer'])
    expect(firmStripLines(row({ status: 'NONE' }), 5)).toEqual([])
    expect(firmStripLines(row({ status: 'UNKNOWN' }), 5)).toEqual([])
    expect(firmStripLines(null, 5)).toEqual([])
  })

  it('a member of a customer network says so', () => {
    const network = { frn: '195351', name: "St. James's Place", status: 'CUSTOMER' }
    expect(firmStripLines(row({ status: 'NONE', network }), null)).toEqual(["Network St. James's Place is an Obsidian customer"])
    expect(firmStripLines(row({ status: 'NONE', network: { ...network, status: 'NONE' } }), null)).toEqual([])
  })

  it('map panel short status', () => {
    expect(shortStatus('customer')).toBe('Obsidian customer')
    expect(shortStatus('signing_up')).toBe('Signing up')
    expect(shortStatus('former')).toBe('Former customer')
    expect(shortStatus(null)).toBeNull()
  })
})

describe('Obsidian filters in the URL', () => {
  it('round-trips obsidian, near and the prospect lists', () => {
    const { filters } = fromSearch('?obsidian=customer&obsidian=former,none&near=1000517&prospects=expand')
    expect(filters.obsidian).toEqual(['customer', 'former', 'none'])
    expect(filters.near).toBe('1000517')
    expect(filters.prospects).toBe('expand')
    expect(toParams('', filters).toString()).toBe('prospects=expand&obsidian=customer&obsidian=former&obsidian=none&near=1000517')
    expect(fromSearch('?prospects=winback').filters.prospects).toBe('winback')
    expect(fromSearch('?prospects=advisers').filters.prospects).toBe(true)
    // Bad values are dropped; defaults stay equal without them.
    const bad = fromSearch('?obsidian=maybe&near=<x>').filters
    expect(bad.obsidian).toBeUndefined()
    expect(bad.near).toBeUndefined()
  })
})

describe('firm page strip', () => {
  const firm = (obsidian: FirmObsidian | null, over: Partial<Firm> = {}): Firm =>
    ({
      frn: '123456',
      name: 'Test Wealth Ltd',
      status: 'Authorised',
      status_label: 'Authorised',
      type: 'Directly authorised',
      active_state: 'active',
      contacts: [],
      services: [],
      data_issues: [],
      members: null,
      seed_estimates: null,
      region: null,
      network: null,
      is_network: false,
      client_facing_count: 9,
      obsidian,
      ...over,
    }) as unknown as Firm

  it('status, upsell, proof lines linking to filtered lists, and the source', () => {
    const o = row({
      nearby_customers: { count: 3, miles: 10 },
      network_coverage: { network_frn: '408285', name: 'Openwork', firms: 57, customers: 12 },
    })
    render(<FirmHeader firm={firm(o)} obsidian={OK} />)
    const strip = screen.getByLabelText('Obsidian')
    expect(within(strip).getByText('Obsidian customer since 14 March 2025 · 4 active advisers on Obsidian')).toBeInTheDocument()
    expect(within(strip).getByText('Uses Obsidian for 4 of 9 advisers')).toBeInTheDocument()
    expect(within(strip).getByRole('link', { name: '3 Obsidian customers within 10 miles' })).toHaveAttribute(
      'href',
      '/?obsidian=customer&near=123456',
    )
    expect(within(strip).getByRole('link', { name: '12 of 57 Openwork firms use Obsidian' })).toHaveAttribute(
      'href',
      '/?network=408285&obsidian=customer',
    )
    expect(within(strip).getByText('Source: Metabase mock, fetched 10 Dec')).toBeInTheDocument()
    expect(screen.queryByRole('note')).toBeNull()
  })

  it('stale: the note under the strip', () => {
    render(<FirmHeader firm={firm(row())} obsidian={STALE} />)
    expect(screen.getByRole('note')).toHaveTextContent('Obsidian status as of 1 December 2026. Latest update failed:')
  })

  it('not a customer with nothing to prove, unknown, or no data: no strip', () => {
    for (const o of [row({ status: 'NONE' }), row({ status: 'UNKNOWN' }), null]) {
      const { container, unmount } = render(<FirmHeader firm={firm(o)} obsidian={o?.status === 'UNKNOWN' ? { ...OK, state: 'unknown' } : OK} />)
      expect(container.querySelector('.sheet-obsidian')).toBeNull()
      unmount()
    }
  })
})

describe('regulatory status filter dropped', () => {
  it("old links' status= is ignored; type and obsidian still apply", () => {
    const { filters } = fromSearch('?status=Authorised&type=Directly%20authorised&obsidian=customer')
    expect(filters).not.toHaveProperty('status')
    expect(filters.type).toEqual(['Directly authorised'])
    expect(toParams('', filters).toString()).toBe('type=Directly+authorised&obsidian=customer')
  })
})
