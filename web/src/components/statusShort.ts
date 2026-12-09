import type { ActiveState } from '../api/types'

/** Whether a firm is live, for the results table's Status column:
 *  "Active", "Applied to cancel", "Closed" or "Unknown". The full regulatory
 *  status goes in a tooltip (the Type column says what kind of firm it is). */
export function liveStatus(label: string | null, state: ActiveState): string {
  if (state === 'closed') return 'Closed'
  if (state === 'unknown' || label === null) return 'Unknown'
  if (label === 'Authorised - applied to cancel') return 'Applied to cancel'
  return 'Active'
}

/** The full status for the tooltip, as the firm page says it. */
export function fullStatus(label: string | null, state: ActiveState): string {
  if (state === 'unknown') return label && !/unknown/i.test(label) ? `${label} (status unknown)` : (label ?? 'Status unknown')
  return label ?? (state === 'closed' ? 'Closed' : 'Active')
}
