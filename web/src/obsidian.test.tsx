import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import type { Firm, FirmObsidian, ObsidianMeta } from './api/types'
import { FirmHeader } from './firm/FirmHeader'
import { UNKNOWN_WARNING, firmObsidianText, staleText } from './obsidian'

const STALE: ObsidianMeta = { state: 'stale', as_of: '2026-12-01T09:00:00Z', error: 'no answer from Metabase (is the server running?)' }
const row = (over: Partial<FirmObsidian> = {}): FirmObsidian => ({
  status: 'CUSTOMER',
  firm_count: 1,
  active_adviser_count: 4,
  first_signed_up: '2025-03-14',
  ...over,
})

describe('Obsidian status text', () => {
  it('stale: as of the original fetch date, with the reason', () => {
    expect(staleText(STALE)).toBe(
      'Obsidian status as of 1 December 2026. Latest update failed: no answer from Metabase (is the server running?)',
    )
    for (const state of ['ok', 'unknown', 'off'] as const) {
      expect(staleText({ ...STALE, state })).toBeNull()
    }
    expect(staleText(undefined)).toBeNull()
  })

  it('a line per status; UNKNOWN is not "not a customer"', () => {
    expect(firmObsidianText(row())).toBe('Obsidian customer since March 2025: 4 active advisers')
    expect(firmObsidianText(row({ active_adviser_count: 1 }))).toBe('Obsidian customer since March 2025: 1 active adviser')
    expect(firmObsidianText(row({ status: 'SIGNING_UP', active_adviser_count: 0 }))).toBe('Signing up to Obsidian')
    expect(firmObsidianText(row({ status: 'FORMER' }))).toBe('Former Obsidian customer')
    expect(firmObsidianText(row({ status: 'NONE' }))).toBe('Not an Obsidian customer')
    const unknown = firmObsidianText(row({ status: 'UNKNOWN' }))
    expect(unknown).toBe("Obsidian status unknown: customers couldn't be loaded")
    expect(unknown).not.toMatch(/not an obsidian customer/i)
    expect(firmObsidianText(null)).toBeNull()
    expect(UNKNOWN_WARNING).toBe("Obsidian customers couldn't be loaded; customers may appear in this list.")
  })
})

describe('firm header Obsidian line', () => {
  const firm = (obsidian: FirmObsidian | null): Firm =>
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
      client_facing_count: null,
      obsidian,
    }) as unknown as Firm

  it('shows the status, with the stale note when the list is old', () => {
    render(<FirmHeader firm={firm(row())} obsidian={STALE} />)
    expect(screen.getByText('Obsidian customer since March 2025: 4 active advisers')).toBeInTheDocument()
    expect(screen.getByRole('note')).toHaveTextContent('Obsidian status as of 1 December 2026. Latest update failed:')
  })

  it('UNKNOWN: says unknown, no stale note', () => {
    render(<FirmHeader firm={firm(row({ status: 'UNKNOWN', active_adviser_count: 0 }))} obsidian={{ state: 'unknown', as_of: null, error: 'x' }} />)
    expect(screen.getByText("Obsidian status unknown: customers couldn't be loaded")).toBeInTheDocument()
    expect(screen.queryByRole('note')).toBeNull()
  })

  it('no status from the server: no line', () => {
    const { container } = render(<FirmHeader firm={firm(null)} />)
    expect(container.querySelector('.sheet-obsidian')).toBeNull()
  })
})
