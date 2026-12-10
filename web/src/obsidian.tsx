import type { Firm, FirmObsidian, ObsidianMeta } from './api/types'
import { Link } from './components/Link'
import { DEFAULT_FILTERS, type Filters, listSearch } from './filters'
import { TAB_PATHS } from './router'
import { fmt, longDate } from './text'

const SHORT_MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']

/** Best prospects when the customer list couldn't be loaded at all. */
export const UNKNOWN_WARNING = "Obsidian customers couldn't be loaded; customers may appear in this list."

/** True when the database says who the customers are (fresh or kept). */
export const obsidianKnown = (o: ObsidianMeta | null | undefined) => o?.state === 'ok' || o?.state === 'stale'

/** "10 Dec" from an ISO date or date-time. */
function shortDate(iso: string): string {
  const m = /^(\d{4})-(\d{2})-(\d{2})/.exec(iso)
  const month = m ? SHORT_MONTHS[Number(m[2]) - 1] : undefined
  return m && month ? `${Number(m[3])} ${month}` : iso
}

/** Where Obsidian numbers come from: "Metabase mock, fetched 10 Dec"
 *  ("…, latest update failed" when kept from an earlier build). Null when
 *  there is no list. */
export function obsidianSource(o: ObsidianMeta | null | undefined): string | null {
  if (!obsidianKnown(o) || !o) return null
  const name = o.is_mock || o.source === 'mock' ? 'Metabase mock' : o.source === 'file' ? 'Metabase export' : 'Metabase'
  const when = o.as_of ? `, fetched ${shortDate(o.as_of)}` : ''
  return `${name}${when}${o.state === 'stale' ? ' (latest update failed)' : ''}`
}

/** The source as a small muted note, or nothing. */
export function ObsidianSource({ obsidian, prefix = 'Obsidian: ' }: { obsidian: ObsidianMeta | null | undefined; prefix?: string }) {
  const text = obsidianSource(obsidian)
  return text ? <span className="obsidian-source muted small">{`${prefix}${text}`}</span> : null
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
      <ObsidianSource obsidian={obsidian} prefix="Source: " />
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
