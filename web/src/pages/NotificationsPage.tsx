import { useEffect, useLayoutEffect, useMemo, useState } from 'react'
import { useNotifications } from '../api/hooks'
import type { NotificationItem, NotificationsResponse, TextPart } from '../api/types'
import { copyText } from '../clipboard'
import { shownSource } from '../obsidian'
import { Link } from '../components/Link'
import {
  NO_FEED_FILTERS,
  type FeedFilters,
  actions,
  applyFilters,
  digestCsv,
  digestText,
  feedFiltersFrom,
  feedSearch,
  partHref,
  shortDate,
} from '../notifications/digest'
import { itemKey, markRead, pruneTo, setMuted, useReadState } from '../notifications/state'
import { NOTIFICATIONS_PATH, firmPath, navigate, useLocation } from '../router'

/** History state key for the page's scroll position, saved when a link on
 *  it is followed so Back returns to the same place. */
export const SCROLL_KEY = 'notificationsScrollY'

function rememberScroll() {
  const state = (window.history.state ?? {}) as Record<string, unknown>
  window.history.replaceState({ ...state, [SCROLL_KEY]: window.scrollY }, '')
}

function savedScroll(): number | null {
  const y = (window.history.state as Record<string, unknown> | null)?.[SCROLL_KEY]
  return typeof y === 'number' && Number.isFinite(y) ? y : null
}

/** Today as an ISO date, in the user's time zone. */
export function todayIso(now = new Date()): string {
  const p = (n: number) => String(n).padStart(2, '0')
  return `${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())}`
}

function download(name: string, text: string) {
  const url = URL.createObjectURL(new Blob([text], { type: 'text/csv;charset=utf-8' }))
  const a = document.createElement('a')
  a.href = url
  a.download = name
  document.body.append(a)
  a.click()
  a.remove()
  URL.revokeObjectURL(url)
}

export function NotificationsPage() {
  const q = useNotifications()
  if (q.isPending) return <div className="page muted">Loading notifications…</div>
  if (q.isError) return <div className="page error">Couldn't load notifications: {q.error.message}</div>
  return <Feed data={q.data} />
}

export function Feed({ data, today = todayIso() }: { data: NotificationsResponse; today?: string }) {
  const state = useReadState()
  const { search } = useLocation()
  const filters = feedFiltersFrom(search)
  const setFilters = (f: FeedFilters) => navigate(NOTIFICATIONS_PATH + feedSearch(f), { replace: true })
  const [copied, setCopied] = useState<string | null>(null)
  const labels = useMemo(() => Object.fromEntries(data.types.map((t) => [t.type, t.label])), [data.types])

  // Forget read marks for items that have gone.
  useEffect(() => pruneTo(data.items), [data.items])

  // Back from a firm, person or the map: where the user was.
  useLayoutEffect(() => {
    const y = savedScroll()
    if (y !== null) window.scrollTo(0, y)
  }, [])

  const muted = state.muted
  const read = useMemo(() => new Set(state.read), [state.read])
  const shown = applyFilters(data.items, filters, muted)
  const unshown = applyFilters(data.items, { ...filters, type: '' }, muted)
  const counts = new Map<string, number>()
  for (const i of unshown) counts.set(i.type, (counts.get(i.type) ?? 0) + 1)
  const allCounts = new Map<string, number>()
  for (const i of data.items) allCounts.set(i.type, (allCounts.get(i.type) ?? 0) + 1)

  const regions = [...new Set(data.items.map((i) => i.region).filter((r): r is string => !!r))].sort()
  const networks = [
    ...new Map(
      data.items.filter((i) => i.network_frn).map((i) => [i.network_frn!, i.network_name ?? `FRN ${i.network_frn}`]),
    ),
  ].sort((a, b) => a[1].localeCompare(b[1]))
  const unread = shown.filter((i) => !read.has(itemKey(i)))
  const filtered = JSON.stringify(filters) !== JSON.stringify(NO_FEED_FILTERS)
  const set = (patch: Partial<FeedFilters>) => setFilters({ ...filters, ...patch })

  const copyDigest = async () => {
    const ok = await copyText(digestText(shown, labels, today))
    setCopied(ok ? 'Digest copied' : "Couldn't copy: your browser blocked the clipboard")
  }

  return (
    // Any link followed from the page (capture: before it navigates) saves
    // the scroll position in this history entry.
    <div
      className="page notifications"
      onClickCapture={(e) => {
        if ((e.target as Element).closest('a[href]')) rememberScroll()
      }}
    >
      <div className="notifications-head">
        <h1 className="notifications-title">Notifications</h1>
        <div className="notifications-tools">
          <button type="button" className="btn" onClick={copyDigest} title="The last 7 days of the items shown, as plain text">
            Copy weekly digest
          </button>
          <button
            type="button"
            className="btn"
            onClick={() => download(`notifications-${today}.csv`, digestCsv(shown, today))}
            title="The last 7 days of the items shown, as CSV"
          >
            Export digest CSV
          </button>
          <button type="button" className="btn" disabled={unread.length === 0} onClick={() => markRead(shown.map(itemKey))}>
            Mark all as read
          </button>
        </div>
      </div>
      {copied && (
        <p className="muted small" role="status">
          {copied}
        </p>
      )}

      {data.snapshots === null && (
        <div className="panel notifications-notice" role="note">
          <strong>Notifications need two FCA Register snapshots</strong>
          {data.reason && <p className="muted">{data.reason}</p>}
        </div>
      )}
      {!data.moves_enabled && data.moves_reason && (
        <p className="note">
          {data.moves_reason}
          {data.hidden > 0 && ` (${data.hidden} hidden)`}
        </p>
      )}

      <ul className="notification-groups" aria-label="By type">
        {data.types
          .filter((t) => allCounts.has(t.type))
          .map((t) => {
            const isMuted = muted.includes(t.type)
            const on = filters.type === t.type
            return (
              <li key={t.type} className="notification-group">
                <button
                  type="button"
                  className={on ? 'fchip fchip-on' : 'fchip'}
                  aria-pressed={on}
                  disabled={isMuted}
                  onClick={() => set({ type: on ? '' : t.type })}
                >
                  {t.label}
                  <span className="facet-count">{isMuted ? 'muted' : (counts.get(t.type) ?? 0)}</span>
                </button>
                <button
                  type="button"
                  className="link-button small"
                  onClick={() => {
                    setMuted(t.type, !isMuted)
                    if (!isMuted && on) set({ type: '' })
                  }}
                  aria-label={`${isMuted ? 'Unmute' : 'Mute'} ${t.label}`}
                >
                  {isMuted ? 'Unmute' : 'Mute'}
                </button>
              </li>
            )
          })}
      </ul>

      <div className="notification-filters">
        <label>
          <span>Type</span>
          <select value={filters.type} onChange={(e) => set({ type: e.target.value })}>
            <option value="">All types</option>
            {data.types
              .filter((t) => allCounts.has(t.type) && !muted.includes(t.type))
              .map((t) => (
                <option key={t.type} value={t.type}>
                  {t.label}
                </option>
              ))}
          </select>
        </label>
        <label>
          <span>Region</span>
          <select value={filters.region} onChange={(e) => set({ region: e.target.value })}>
            <option value="">All regions</option>
            {regions.map((r) => (
              <option key={r} value={r}>
                {r}
              </option>
            ))}
          </select>
        </label>
        <label>
          <span>Network</span>
          <select value={filters.network} onChange={(e) => set({ network: e.target.value })}>
            <option value="">All networks</option>
            {networks.map(([frn, name]) => (
              <option key={frn} value={frn}>
                {name}
              </option>
            ))}
          </select>
        </label>
        <label>
          <span>From</span>
          <input type="date" value={filters.from} max={filters.to || undefined} onChange={(e) => set({ from: e.target.value })} />
        </label>
        <label>
          <span>To</span>
          <input type="date" value={filters.to} min={filters.from || undefined} onChange={(e) => set({ to: e.target.value })} />
        </label>
        {filtered && (
          <button type="button" className="link-button small" onClick={() => setFilters(NO_FEED_FILTERS)}>
            Clear filters
          </button>
        )}
      </div>

      <p className="muted small notifications-count">
        {shown.length} {shown.length === 1 ? 'item' : 'items'}, {unread.length} unread
      </p>
      {shown.length === 0 ? (
        <p className="empty">{data.items.length === 0 ? 'Nothing to tell you yet.' : 'No notifications match these filters.'}</p>
      ) : (
        <ol className="notification-feed">
          {shown.map((i) => (
            <Row key={i.id} item={i} label={labels[i.type] ?? i.type} unread={!read.has(itemKey(i))} />
          ))}
        </ol>
      )}
    </div>
  )
}

function Row({ item: i, label, unread }: { item: NotificationItem; label: string; unread: boolean }) {
  return (
    <li className={unread ? 'notification notification-unread' : 'notification'}>
      <span className="notification-date nowrap">{shortDate(i.date)}</span>
      <div className="notification-body">
        <div>
          <span className="notification-type">{label}</span>
          {unread && <span className="visually-hidden"> (unread)</span>}{' '}
          <Parts parts={i.title_parts ?? [{ text: i.title }]} item={i} />
        </div>
        <div className="muted small">
          {i.detail && (
            <>
              <Parts parts={i.detail_parts ?? [{ text: i.detail }]} item={i} /> ·{' '}
            </>
          )}
          {networkNotNamed(i) && (
            <>
              Network:{' '}
              <Link href={firmPath(i.network_frn!)} onClick={() => markRead([itemKey(i)])}>
                {i.network_name ?? `FRN ${i.network_frn}`}
              </Link>{' '}
              ·{' '}
            </>
          )}
          {shownSource(i.source) && <>Source: {shownSource(i.source)}</>}
        </div>
      </div>
      <span className="notification-actions">
        {actions(i).map((a) => (
          <Link key={a.href} href={a.href} onClick={() => markRead([itemKey(i)])}>
            {a.label}
          </Link>
        ))}
        {unread && (
          <button type="button" className="link-button small" onClick={() => markRead([itemKey(i)])}>
            Mark read
          </button>
        )}
      </span>
    </li>
  )
}

/** The item has a network its text doesn't link (e.g. a firm's network on a
 *  new permission): shown, linked, beside the source. */
function networkNotNamed(i: NotificationItem): boolean {
  if (!i.network_frn) return false
  const parts = [...(i.title_parts ?? []), ...(i.detail_parts ?? [])]
  return !parts.some((p) => p.frn === i.network_frn)
}

/** Text with its firms, people and event town as links (same tab). */
function Parts({ parts, item }: { parts: TextPart[]; item: NotificationItem }) {
  return (
    <>
      {parts.map((p, n) => {
        const href = partHref(p, item.event)
        return href ? (
          <Link key={n} href={href} className="notification-link" onClick={() => markRead([itemKey(item)])}>
            {p.text}
          </Link>
        ) : (
          <span key={n}>{p.text}</span>
        )
      })}
    </>
  )
}
