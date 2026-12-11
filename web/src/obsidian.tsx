import type { Firm, FirmObsidian, ObsidianMeta } from './api/types'
import { Link } from './components/Link'
import { DEFAULT_FILTERS, type Filters, listSearch } from './filters'
import { TAB_PATHS } from './router'
import { fmt, longDate } from './text'

/** Best prospects when the customer list couldn't be loaded at all. */
export const UNKNOWN_WARNING = "Obsidian customers couldn't be loaded; customers may appear in this list."

/** True when the database says who the customers are (fresh or kept). */
export const obsidianKnown = (o: ObsidianMeta | null | undefined) => o?.state === 'ok' || o?.state === 'stale'


// Where the Obsidian list came from and when it was fetched stay in the
// API (meta.obsidian.source / as_of) and build_stat for checking, but are
// never shown: only the stale warning below is.

/** A notification's source to show: null for the Obsidian list's own
 *  ("Metabase mock, fetched 10 Dec", "Metabase, fetched …"), which isn't
 *  displayed or exported; other sources as they are. */
export function shownSource(source: string | null | undefined): string | null {
  const s = source?.trim()
  return s && !/^Metabase\b/i.test(s) ? s : null
}

/** "Obsidian status as of 1 December 2026. Latest update failed: <reason>"
 *  when the build kept the previous list; null otherwise. */
export function staleText(o: ObsidianMeta | null | undefined): string | null {
  if (o?.state !== 'stale') return null
  const date = o.as_of ? longDate(o.as_of.slice(0, 10)) : 'an earlier build'
  return `Obsidian status as of ${date}. Latest update failed: ${o.error ?? 'unknown error'}`
}

/** The firm page's top strip, as lines:
 *  "Obsidian customer since 14 March 2025 · 4 active advisers on Obsidian",
 *  "Signing up", "Former customer"; the upsell ("Uses Obsidian for 4 of 9
 *  advisers") when the register counts more advisers; and for a member of a
 *  customer network, "Network X is an Obsidian customer". Empty for
 *  everything else (not a customer, unknown, no data). */
export function firmStripLines(o: FirmObsidian | null | undefined, registerAdvisers: number | null | undefined): string[] {
  if (!o) return []
  const lines: string[] = []
  if (o.status === 'CUSTOMER') {
    const n = o.active_adviser_count
    const since = o.first_signed_up ? ` since ${longDate(o.first_signed_up)}` : ''
    lines.push(`Obsidian customer${since} · ${fmt(n)} active adviser${n === 1 ? '' : 's'} on Obsidian`)
    if (registerAdvisers != null && n < registerAdvisers) {
      lines.push(`Uses Obsidian for ${fmt(n)} of ${fmt(registerAdvisers)} advisers`)
    }
  } else if (o.status === 'SIGNING_UP') {
    lines.push('Signing up')
  } else if (o.status === 'FORMER') {
    lines.push('Former customer')
  }
  if (o.network?.status === 'CUSTOMER') {
    lines.push(`Network ${o.network.name ?? `FRN ${o.network.frn}`} is an Obsidian customer`)
  }
  return lines
}

/** A list link with only these filters. */
const listHref = (f: Partial<Filters>) => TAB_PATHS.list + listSearch('', { ...DEFAULT_FILTERS, ...f })

/** The strip on the firm page: status lines, then proof lines (customers
 *  nearby, customers in the same network), each with the source. Nothing
 *  when there is nothing to say. */
export function FirmObsidianStrip({ firm, obsidian }: { firm: Firm; obsidian?: ObsidianMeta }) {
  const o = firm.obsidian
  const registerAdvisers = firm.advisers?.count ?? firm.client_facing_count
  const lines = firmStripLines(o, registerAdvisers)
  const near = o?.nearby_customers
  const net = o?.network_coverage
  const proof = obsidianKnown(obsidian) && (near || net)
  if (lines.length === 0 && !proof) return null
  return (
    <div className="sheet-obsidian" aria-label="Obsidian">
      {lines.map((l, i) => (
        <p key={l} className={i === 0 && o?.status ? `obsidian-status obsidian-${o.status.toLowerCase()}` : 'obsidian-status'}>
          {l}
        </p>
      ))}
      {proof && (
        <ul className="obsidian-proof" aria-label="Obsidian nearby and in the network">
          {near && (
            <li>
              <Link href={listHref({ near: firm.frn, obsidian: ['customer'] })}>
                {fmt(near.count)} Obsidian customer{near.count === 1 ? '' : 's'} within {near.miles} miles
              </Link>
            </li>
          )}
          {net && net.firms > 0 && (
            <li>
              <Link href={listHref({ network: [net.network_frn], obsidian: ['customer'] })}>
                {fmt(net.customers)} of {fmt(net.firms)} {net.name ?? `FRN ${net.network_frn}`} firms use Obsidian
              </Link>
            </li>
          )}
        </ul>
      )}
      <ObsidianStaleNote obsidian={obsidian} small />
    </div>
  )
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

/** The map panel's short status, or null. */
export function shortStatus(s: string | null | undefined): string | null {
  return s === 'customer' ? 'Obsidian customer' : s === 'signing_up' ? 'Signing up' : s === 'former' ? 'Former customer' : null
}
