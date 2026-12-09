import type { ActiveState } from '../api/types'

/** A short status for the results table; the full text goes in a tooltip.
 *  "Authorised", "Appointed rep.", "Applied to cancel", "Closed", "Unknown". */
export function shortStatus(label: string | null, state: ActiveState): string {
  if (state === 'closed') return 'Closed'
  if (state === 'unknown') return 'Unknown'
  switch (label) {
    case 'Authorised':
      return 'Authorised'
    case 'Appointed Representative':
      return 'Appointed rep.'
    case 'Authorised - applied to cancel':
      return 'Applied to cancel'
    case null:
      return 'Unknown'
    default:
      return label
  }
}

/** The full status for the tooltip, as the firm page says it. */
export function fullStatus(label: string | null, state: ActiveState): string {
  if (state === 'unknown') return label && !/unknown/i.test(label) ? `${label} (status unknown)` : (label ?? 'Status unknown')
  return label ?? (state === 'closed' ? 'Closed' : 'Active')
}
