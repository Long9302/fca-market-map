// The results table's columns: four fixed ones (Name with the FRN under it,
// Location (the town), Type with the network, Status) and optional ones picked in the Columns menu.
// Advisers is offered (and shown by default) only once some firm has an
// adviser count from the FCA Register.
// The choice and the row density are remembered in localStorage; the
// columns also go in the list URL (`cols`) so a shared link shows them.

import type { SearchResult } from '../api/types'

export type ColumnId = 'advisers' | 'postcode' | 'region' | 'district' | 'phone'

/** `field` is the /api/search field the column shows. Every option needs one
 *  the API sends: `search_hits_carry_every_column_field` (Rust) and
 *  scripts/check.sh check that against this list. */
export const OPTIONAL_COLUMNS: { id: ColumnId; label: string; header: string; field: keyof SearchResult }[] = [
  // Size by firm type: member firms for a network, advisers otherwise.
  { id: 'advisers', label: 'Size (member firms or advisers)', header: 'Size', field: 'advisers' },
  { id: 'postcode', label: 'Postcode', header: 'Postcode', field: 'postcode' },
  { id: 'region', label: 'Region', header: 'Region', field: 'region' },
  { id: 'district', label: 'District', header: 'District', field: 'district' },
  { id: 'phone', label: 'Phone', header: 'Phone', field: 'phone' },
]
const IDS = new Set<string>(OPTIONAL_COLUMNS.map((c) => c.id))
/** The default without adviser data. */
export const DEFAULT_COLUMNS: ColumnId[] = []

/** Advisers by default once there is adviser data, else no extra columns. */
export const defaultColumns = (hasAdvisers = false): ColumnId[] => (hasAdvisers ? ['advisers'] : DEFAULT_COLUMNS)

/** The Columns menu's options: no Advisers without adviser data. */
export const offeredColumns = (hasAdvisers = false) =>
  OPTIONAL_COLUMNS.filter((c) => hasAdvisers || c.id !== 'advisers')

export type Density = 'compact' | 'comfortable'
export const DEFAULT_DENSITY: Density = 'comfortable'

export const COLUMNS_KEY = 'results-columns'
export const DENSITY_KEY = 'results-density'

/** Known ids in menu order, without duplicates; unknown ones are dropped. */
export function parseColumns(raw: string | null | undefined): ColumnId[] | null {
  if (raw === null || raw === undefined) return null
  const wanted = new Set(raw.split(',').map((s) => s.trim()))
  return OPTIONAL_COLUMNS.map((c) => c.id).filter((id) => wanted.has(id) && IDS.has(id))
}

/** The `cols` URL value: null for the default (no parameter). */
export function columnsParam(cols: ColumnId[], hasAdvisers = false): string | null {
  return sameColumns(cols, defaultColumns(hasAdvisers)) ? null : cols.join(',')
}

export const sameColumns = (a: ColumnId[], b: ColumnId[]) => a.length === b.length && a.every((id, i) => id === b[i])

function read(key: string): string | null {
  try {
    return window.localStorage.getItem(key)
  } catch {
    return null
  }
}
function write(key: string, value: string | null) {
  try {
    if (value === null) window.localStorage.removeItem(key)
    else window.localStorage.setItem(key, value)
  } catch {
    // Private mode etc.: the choice applies but isn't remembered.
  }
}

export const storedColumns = (): ColumnId[] | null => parseColumns(read(COLUMNS_KEY))
export const saveColumns = (cols: ColumnId[], hasAdvisers = false) =>
  write(COLUMNS_KEY, columnsParam(cols, hasAdvisers) === null ? null : cols.join(','))

export function storedDensity(): Density {
  const v = read(DENSITY_KEY)
  return v === 'compact' || v === 'comfortable' ? v : DEFAULT_DENSITY
}
export const saveDensity = (d: Density) => write(DENSITY_KEY, d === DEFAULT_DENSITY ? null : d)

/** Columns to show: the URL's when it has them (a shared link), else the
 *  remembered choice, else the default; never Advisers without adviser data. */
export function effectiveColumns(urlCols: string | null, hasAdvisers = false): ColumnId[] {
  const cols = parseColumns(urlCols) ?? storedColumns() ?? defaultColumns(hasAdvisers)
  return hasAdvisers ? cols : cols.filter((c) => c !== 'advisers')
}

/** Widths in rem (matching .col-* in index.css), for the table's minimum
 *  width: the name keeps at least NAME_MIN_REM; past that the table scrolls. */
const FIXED_REM = 10 + 17 + 9.5
const NAME_MIN_REM = 12
const OPTIONAL_REM: Record<ColumnId, number> = {
  advisers: 6, postcode: 6.5, region: 9, district: 9, phone: 8.5,
}
export const tableMinWidth = (cols: ColumnId[]) =>
  `${NAME_MIN_REM + FIXED_REM + cols.reduce((sum, c) => sum + OPTIONAL_REM[c], 0)}rem`
