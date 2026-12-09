import type { ActiveState } from '../api/types'

/** Whether a firm is live, for the results table's Status column: "Active",
 *  or "Unknown" for network stubs (closed firms aren't loaded). The full
 *  regulatory status goes in a tooltip (the Type column says what kind of
 *  firm it is). */
export function liveStatus(label: string | null, state: ActiveState): string {
  return state === 'unknown' || label === null ? 'Unknown' : 'Active'
}

/** The full status for the tooltip, as the firm page says it. */
export function fullStatus(label: string | null, state: ActiveState): string {
  if (state === 'unknown') return label && !/unknown/i.test(label) ? `${label} (status unknown)` : (label ?? 'Status unknown')
  return label ?? 'Active'
}
