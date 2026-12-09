import type { MapFirmProps } from '../api/types'

export const PANEL_LIMIT = 20

/** Firms sorted by name (unnamed last, then by FRN), the first `limit` of
 *  them, and how many more there are. */
export function panelRows(firms: MapFirmProps[], limit = PANEL_LIMIT): { rows: MapFirmProps[]; more: number } {
  const sorted = [...firms].sort((a, b) => {
    if (a.name === null || b.name === null) return a.name === b.name ? a.frn.localeCompare(b.frn) : a.name === null ? 1 : -1
    return a.name.localeCompare(b.name, 'en-GB', { sensitivity: 'base', numeric: true }) || a.frn.localeCompare(b.frn)
  })
  return { rows: sorted.slice(0, limit), more: Math.max(0, sorted.length - limit) }
}
