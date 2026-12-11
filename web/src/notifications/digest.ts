// Filtering, links and the weekly digest (plain text and CSV) for the
// Notifications page.
import type { NotificationEvent, NotificationItem, TextPart } from '../api/types'
import { shownSource } from '../obsidian'
import { firmPath, personPath } from '../router'

export interface FeedFilters {
  type: string
  region: string
  network: string
  /** ISO dates, inclusive; '' for open. */
  from: string
  to: string
}

export const NO_FEED_FILTERS: FeedFilters = { type: '', region: '', network: '', from: '', to: '' }

export function applyFilters(items: NotificationItem[], f: FeedFilters, muted: string[]): NotificationItem[] {
  const m = new Set(muted)
  return items.filter(
    (i) =>
      !m.has(i.type) &&
      (!f.type || i.type === f.type) &&
      (!f.region || i.region === f.region) &&
      (!f.network || i.network_frn === f.network) &&
      (!f.from || i.date >= f.from) &&
      (!f.to || i.date <= f.to),
  )
}

/** ISO date `days` before `today` (an ISO date). */
export function daysBefore(today: string, days: number): string {
  const d = new Date(`${today}T00:00:00Z`)
  d.setUTCDate(d.getUTCDate() - days)
  return d.toISOString().slice(0, 10)
}

/** Items in the 7 days to `today` (inclusive), newest first. */
export function lastWeek(items: NotificationItem[], today: string): NotificationItem[] {
  const from = daysBefore(today, 6)
  return items.filter((i) => i.date >= from && i.date <= today).sort((a, b) => b.date.localeCompare(a.date))
}

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']

/** "14 Jan 2027". */
export function shortDate(iso: string): string {
  const [y, m, d] = iso.split('-').map(Number)
  return y && m && d ? `${d} ${MONTHS[m - 1]} ${y}` : iso
}

/** The map around an event: firms within 20 miles, centred on it and
 *  zoomed to show about that far. */
export function eventMapHref(e: Pick<NotificationEvent, 'id' | 'latitude' | 'longitude'>): string {
  const at = e.latitude !== null && e.longitude !== null ? `&at=${e.latitude.toFixed(4)},${e.longitude.toFixed(4)},9` : ''
  return `/map?event=${e.id}${at}`
}

/** Where a part links: a firm or person page, or the map around an event. */
export function partHref(p: TextPart, event: NotificationEvent | null): string | null {
  if (p.frn) return firmPath(p.frn)
  if (p.irn) return personPath(p.irn)
  if (p.event !== undefined) {
    return event && event.id === p.event ? eventMapHref(event) : `/map?event=${p.event}`
  }
  return null
}

// ---- the feed's filters, kept in the page's URL ----

const FILTER_KEYS = ['type', 'region', 'network', 'from', 'to'] as const
const ISO = /^\d{4}-\d{2}-\d{2}$/

export function feedFiltersFrom(search: string): FeedFilters {
  const p = new URLSearchParams(search)
  const get = (k: string) => p.get(k)?.trim() ?? ''
  const date = (k: string) => (ISO.test(get(k)) ? get(k) : '')
  return { type: get('type'), region: get('region'), network: get('network'), from: date('from'), to: date('to') }
}

export function feedSearch(f: FeedFilters): string {
  const p = new URLSearchParams()
  for (const k of FILTER_KEYS) if (f[k]) p.set(k, f[k])
  return p.size ? `?${p}` : ''
}

export interface Action {
  label: string
  href: string
}

/** The item's links: the firm (and the other firm or person), or the map
 *  and list around an event. */
export function actions(i: NotificationItem): Action[] {
  const out: Action[] = []
  if (i.event) {
    out.push({ label: 'View on map', href: eventMapHref(i.event) })
    out.push({ label: 'View list', href: `/?event=${i.event.id}&prospects=true` })
    return out
  }
  if (i.irn) out.push({ label: 'Open person', href: personPath(i.irn) })
  if (i.firm_frn) out.push({ label: 'Open firm', href: firmPath(i.firm_frn) })
  if (i.type === 'new_firm' && i.firm_frn) out.push({ label: 'View on map', href: `/map?near=${encodeURIComponent(i.firm_frn)}` })
  if (i.other_frn && !i.irn) {
    out.push({
      label: i.network_frn === i.other_frn ? 'Open network' : 'Open other firm',
      href: firmPath(i.other_frn),
    })
  }
  return out
}

/** The digest as plain text, for an email to the team. */
export function digestText(
  items: NotificationItem[],
  labels: Record<string, string>,
  today: string,
  origin = window.location.origin,
): string {
  const week = lastWeek(items, today)
  const head = `Notifications, ${shortDate(daysBefore(today, 6))} to ${shortDate(today)}: ${week.length} ${
    week.length === 1 ? 'item' : 'items'
  }`
  if (week.length === 0) return `${head}\n`
  const groups = new Map<string, NotificationItem[]>()
  for (const i of week) groups.set(i.type, [...(groups.get(i.type) ?? []), i])
  const lines = [head, '']
  for (const [type, list] of groups) {
    lines.push(`${labels[type] ?? type} (${list.length})`)
    for (const i of list) {
      const link = actions(i)[0]
      lines.push(`- ${shortDate(i.date)}: ${i.title}${i.detail ? `. ${i.detail}` : ''}`)
      const source = shownSource(i.source)
      const tail = [link ? `${origin}${link.href}` : null, source ? `Source: ${source}` : null].filter(Boolean).join(' · ')
      if (tail) lines.push(`  ${tail}`)
    }
    lines.push('')
  }
  return lines.join('\n')
}

const CSV_COLUMNS = [
  'date',
  'type',
  'title',
  'detail',
  'firm_frn',
  'firm_name',
  'other_frn',
  'other_name',
  'irn',
  'region',
  'network_frn',
  'network_name',
  'source',
] as const

function cell(v: unknown): string {
  const s = v === null || v === undefined ? '' : String(v)
  // A leading = + - @ would run as a formula in a spreadsheet.
  const safe = /^[=+\-@\t\r]/.test(s) ? `'${s}` : s
  return /[",\n\r]/.test(safe) ? `"${safe.replace(/"/g, '""')}"` : safe
}

export function digestCsv(items: NotificationItem[], today: string): string {
  const week = lastWeek(items, today)
  const rows = [CSV_COLUMNS.join(',')]
  for (const i of week) rows.push(CSV_COLUMNS.map((c) => cell(c === 'source' ? shownSource(i.source) : i[c])).join(','))
  return `${rows.join('\r\n')}\r\n`
}
