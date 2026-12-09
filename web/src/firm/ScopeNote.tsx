import type { Firm } from '../api/types'
import { serviceLabel } from '../text'

/** Shown on an out-of-scope firm's page (reached by a direct link): why it
 *  is normally hidden from the lists, map and counts. */
export function ScopeNote({ firm }: { firm: Firm }) {
  if (firm.in_scope !== false) return null
  const missing = (firm.scope_missing ?? []).map((s) => serviceLabel(s).toLowerCase())
  return (
    <p className="scope-note" role="note">
      <strong>Normally hidden.</strong> The market map covers firms offering advisory, retirement planning and
      investment services; the seed doesn't list {missing.length ? listOf(missing) : 'all three'} for this firm. It
      appears in search, the map and counts only with “Include firms without advisory, retirement and investment
      services” switched on.
    </p>
  )
}

function listOf(items: string[]): string {
  return items.length < 2 ? items.join('') : `${items.slice(0, -1).join(', ')} or ${items[items.length - 1]}`
}
