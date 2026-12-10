import type { FirmObsidian, ObsidianMeta } from './api/types'
import { longDate } from './text'

const MONTHS = [
  'January', 'February', 'March', 'April', 'May', 'June',
  'July', 'August', 'September', 'October', 'November', 'December',
]

/** Best prospects when the customer list couldn't be loaded at all. */
export const UNKNOWN_WARNING = "Obsidian customers couldn't be loaded; customers may appear in this list."

/** "Obsidian status as of 1 December 2026. Latest update failed: <reason>"
 *  when the build kept the previous list; null otherwise. */
export function staleText(o: ObsidianMeta | null | undefined): string | null {
  if (o?.state !== 'stale') return null
  const date = o.as_of ? longDate(o.as_of.slice(0, 10)) : 'an earlier build'
  return `Obsidian status as of ${date}. Latest update failed: ${o.error ?? 'unknown error'}`
}

function monthYear(iso: string | null): string | null {
  const m = iso ? /^(\d{4})-(\d{2})/.exec(iso) : null
  const month = m ? MONTHS[Number(m[2]) - 1] : undefined
  return m && month ? `${month} ${m[1]}` : null
}

/** One line for the firm page: "Obsidian customer since March 2026: 4
 *  active advisers", "Not an Obsidian customer", "Obsidian status unknown…".
 *  Null when the database has no Obsidian status for the firm. */
export function firmObsidianText(o: FirmObsidian | null | undefined): string | null {
  if (!o) return null
  switch (o.status) {
    case 'CUSTOMER': {
      const since = monthYear(o.first_signed_up)
      const n = o.active_adviser_count
      return `Obsidian customer${since ? ` since ${since}` : ''}: ${n} active adviser${n === 1 ? '' : 's'}`
    }
    case 'SIGNING_UP':
      return 'Signing up to Obsidian'
    case 'FORMER':
      return 'Former Obsidian customer'
    case 'NONE':
      return 'Not an Obsidian customer'
    case 'UNKNOWN':
      return "Obsidian status unknown: customers couldn't be loaded"
    default:
      return `Obsidian status: ${o.status}`
  }
}

/** The stale note, or nothing. `small`: the compact form for panels. */
export function ObsidianStaleNote({ obsidian, small = false }: { obsidian: ObsidianMeta | null | undefined; small?: boolean }) {
  const text = staleText(obsidian)
  if (!text) return null
  return (
    <p className={small ? 'obsidian-note small' : 'obsidian-note'} role="note">
      {text}
    </p>
  )
}
