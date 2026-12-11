import { fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { NotificationItem, NotificationsResponse } from '../api/types'
import { Sidebar } from '../components/Sidebar'
import { Feed, SCROLL_KEY } from '../pages/NotificationsPage'
import { matchRoute } from '../router'
import { actions, applyFilters, digestCsv, digestText, lastWeek, NO_FEED_FILTERS } from './digest'
import {
  STORAGE_KEY,
  type ReadState,
  itemKey,
  load,
  markRead,
  prune,
  resetForTests,
  setMuted,
  unreadCount,
  withMuted,
  withRead,
} from './state'

const item = (over: Partial<NotificationItem>): NotificationItem => ({
  id: 1,
  type: 'new_firm',
  date: '2026-12-10',
  firm_frn: '100',
  firm_name: 'Firm 100',
  other_frn: null,
  other_name: null,
  irn: null,
  title: 'Firm 100 is newly authorised',
  detail: null,
  region: 'London',
  network_frn: null,
  network_name: null,
  source: 'Mock FCA data, Nov vs Dec snapshot',
  event: null,
  ...over,
})

const ITEMS = [
  item({ id: 1 }),
  item({ id: 2, type: 'signup_stalled', firm_frn: '200', date: '2026-12-05', region: 'Wales', source: 'Metabase mock, fetched 10 Dec', title: 'Firm 200 has been signing up for 40 days' }),
  item({
    id: 3,
    type: 'firm_joined_network',
    firm_frn: '300',
    other_frn: '900',
    network_frn: '900',
    network_name: 'Net 900',
    date: '2026-11-20',
    title: 'Firm 300 joined Net 900',
  }),
  item({
    id: 4,
    type: 'event_nearby',
    firm_frn: null,
    date: '2026-12-10',
    region: 'Yorkshire and The Humber',
    source: 'Sample events list',
    title: 'Sample Adviser Forum, Leeds, 14 Jan: 34 prospects, 6 customers within 20 miles',
    event: { id: 7, name: 'Sample Adviser Forum', date: '2027-01-14', town: 'Leeds', postcode: 'LS1 2BH', latitude: 53.8, longitude: -1.5, url: null },
  }),
]

const TYPES = [
  { type: 'adviser_left_customer', label: 'Adviser left a customer', person_level: true },
  { type: 'firm_joined_network', label: 'Firm joined a network', person_level: false },
  { type: 'new_firm', label: 'New firm', person_level: false },
  { type: 'signup_stalled', label: 'Sign-up stalled', person_level: false },
  { type: 'event_nearby', label: 'Event nearby', person_level: false },
]
const LABELS = Object.fromEntries(TYPES.map((t) => [t.type, t.label]))

const response = (over: Partial<NotificationsResponse> = {}): NotificationsResponse => ({
  snapshots: { previous: '2026-11-10', latest: '2026-12-10' },
  reason: null,
  moves_enabled: true,
  moves_reason: null,
  types: TYPES,
  items: ITEMS,
  hidden: 0,
  ...over,
})

beforeEach(() => {
  window.localStorage.clear()
  window.history.replaceState(null, '', '/notifications')
  resetForTests()
})
afterEach(() => vi.restoreAllMocks())

describe('read and muted state', () => {
  it('marks read and mutes, counting unread of types not muted', () => {
    let s: ReadState = { read: [], muted: [] }
    expect(unreadCount(ITEMS, s)).toBe(4)
    s = withRead(s, [itemKey(ITEMS[0])])
    expect(unreadCount(ITEMS, s)).toBe(3)
    s = withMuted(s, 'signup_stalled', true)
    expect(unreadCount(ITEMS, s)).toBe(2)
    s = withMuted(s, 'signup_stalled', false)
    expect(unreadCount(ITEMS, s)).toBe(3)
  })

  it('keys items by what they are, not their row id', () => {
    expect(itemKey(ITEMS[0])).toBe(itemKey({ ...ITEMS[0], id: 99 }))
    expect(itemKey(ITEMS[0])).not.toBe(itemKey(ITEMS[1]))
  })

  it('is remembered in localStorage', () => {
    markRead([itemKey(ITEMS[0])])
    setMuted('event_nearby', true)
    resetForTests()
    expect(load()).toEqual({ read: [itemKey(ITEMS[0])], muted: ['event_nearby'] })
    expect(JSON.parse(window.localStorage.getItem(STORAGE_KEY)!).muted).toEqual(['event_nearby'])
  })

  it('survives blocked or broken storage', () => {
    window.localStorage.setItem(STORAGE_KEY, '{not json')
    expect(load()).toEqual({ read: [], muted: [] })
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('blocked')
    })
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('blocked')
    })
    resetForTests()
    expect(load()).toEqual({ read: [], muted: [] })
    expect(() => markRead(['x'])).not.toThrow()
  })

  it('drops read marks for items that have gone', () => {
    const s = { read: [itemKey(ITEMS[0]), 'gone|key'], muted: [] }
    expect(prune(s, ITEMS).read).toEqual([itemKey(ITEMS[0])])
  })
})

describe('filters, links and digest', () => {
  it('filters by type, region, network and dates, leaving muted types out', () => {
    expect(applyFilters(ITEMS, { ...NO_FEED_FILTERS, region: 'Wales' }, []).map((i) => i.id)).toEqual([2])
    expect(applyFilters(ITEMS, { ...NO_FEED_FILTERS, network: '900' }, []).map((i) => i.id)).toEqual([3])
    expect(applyFilters(ITEMS, { ...NO_FEED_FILTERS, from: '2026-12-01', to: '2026-12-09' }, []).map((i) => i.id)).toEqual([2])
    expect(applyFilters(ITEMS, NO_FEED_FILTERS, ['new_firm', 'event_nearby']).map((i) => i.id)).toEqual([2, 3])
  })

  it('links events to the map and list around them, others to their firms', () => {
    expect(actions(ITEMS[3])).toEqual([
      { label: 'View on map', href: '/map?event=7&at=53.8000,-1.5000,9' },
      { label: 'View list', href: '/?event=7&prospects=true' },
    ])
    expect(actions(ITEMS[2]).map((a) => a.label)).toEqual(['Open firm', 'Open network'])
    expect(actions(item({ type: 'adviser_left_customer', irn: 'ABC1', other_frn: '5' }))[0]).toEqual({
      label: 'Open person',
      href: '/person/ABC1',
    })
  })

  it('digests the last 7 days as text and CSV', () => {
    expect(lastWeek(ITEMS, '2026-12-10').map((i) => i.id)).toEqual([1, 4, 2])
    const text = digestText(ITEMS, LABELS, '2026-12-10', 'http://x')
    expect(text.split('\n')[0]).toBe('Notifications, 4 Dec 2026 to 10 Dec 2026: 3 items')
    expect(text).toContain('New firm (1)\n- 10 Dec 2026: Firm 100 is newly authorised')
    expect(text).toContain('http://x/firm/100 · Source: Mock FCA data, Nov vs Dec snapshot')
    expect(text).not.toContain('Net 900')
    // The Obsidian list's source and fetch date are never shown or exported.
    expect(text).not.toMatch(/Metabase|fetched/)
    expect(text).toContain('Firm 200 has been signing up for 40 days\n  http://x/firm/200\n')
    const csv = digestCsv(ITEMS, '2026-12-10').trim().split('\r\n')
    expect(csv).toHaveLength(4)
    expect(csv[0]).toBe('date,type,title,detail,firm_frn,firm_name,other_frn,other_name,irn,region,network_frn,network_name,source')
    expect(csv[2]).toContain('"Sample Adviser Forum, Leeds, 14 Jan: 34 prospects, 6 customers within 20 miles"')
    expect(csv.join('\n')).not.toMatch(/Metabase|fetched/)
    expect(csv[3].endsWith(',')).toBe(true)
  })
})

describe('Notifications page', () => {
  it('groups by type with counts, newest first, each with its source', () => {
    render(<Feed data={response()} today="2026-12-10" />)
    const groups = screen.getByRole('list', { name: 'By type' })
    expect(within(groups).getByRole('button', { name: /^New firm/ })).toHaveTextContent('New firm1')
    expect(within(groups).queryByRole('button', { name: /^Adviser left/ })).toBeNull()
    expect(screen.getByText('Source: Sample events list', { exact: false })).toBeInTheDocument()
    expect(document.body.textContent).not.toMatch(/Metabase|fetched/)
    expect(screen.getByText('4 items, 4 unread')).toBeInTheDocument()
  })

  it('marks all as read and mutes a type', () => {
    render(<Feed data={response()} today="2026-12-10" />)
    fireEvent.click(screen.getByRole('button', { name: 'Mute Sign-up stalled' }))
    expect(screen.getByText('3 items, 3 unread')).toBeInTheDocument()
    expect(screen.queryByText(/signing up for 40 days/)).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Mark all as read' }))
    expect(screen.getByText('3 items, 0 unread')).toBeInTheDocument()
    expect(load().muted).toEqual(['signup_stalled'])
    // The muted type's item wasn't shown, so it stays unread.
    expect(unreadCount(ITEMS, load())).toBe(0)
    fireEvent.click(screen.getByRole('button', { name: 'Unmute Sign-up stalled' }))
    expect(screen.getByText('4 items, 1 unread')).toBeInTheDocument()
  })

  it('filters by type from the group counts', () => {
    render(<Feed data={response()} today="2026-12-10" />)
    fireEvent.click(screen.getByRole('button', { name: /^Event nearby/ }))
    expect(screen.getByText('1 item, 1 unread')).toBeInTheDocument()
    expect(screen.getByRole('link', { name: 'View on map' })).toHaveAttribute('href', '/map?event=7&at=53.8000,-1.5000,9')
  })

  it('says it needs two snapshots on the seed database', () => {
    render(
      <Feed
        data={response({ snapshots: null, reason: 'Collect a snapshot each month.', items: [ITEMS[1]] })}
        today="2026-12-10"
      />,
    )
    expect(screen.getByText('Notifications need two FCA Register snapshots')).toBeInTheDocument()
    expect(screen.getByText('Collect a snapshot each month.')).toBeInTheDocument()
  })

  it('explains when adviser moves are off', () => {
    render(<Feed data={response({ moves_enabled: false, moves_reason: 'Adviser moves are off.', hidden: 12 })} today="2026-12-10" />)
    expect(screen.getByText('Adviser moves are off. (12 hidden)')).toBeInTheDocument()
  })
})

describe('sidebar badge', () => {
  it('shows unread notifications', () => {
    render(<Sidebar current="list" search="" collapsed={false} onToggle={() => {}} unread={5} />)
    const link = screen.getByRole('link', { name: 'Notifications, 5 unread' })
    expect(link).toHaveAttribute('href', '/notifications')
    expect(link).toHaveTextContent('5')
  })

  it('has no badge with nothing unread, and marks the page current', () => {
    render(<Sidebar current="notifications" search="" collapsed={false} onToggle={() => {}} unread={0} />)
    const link = screen.getByRole('link', { name: 'Notifications' })
    expect(link).toHaveAttribute('aria-current', 'page')
    expect(link.querySelector('.nav-badge')).toBeNull()
  })
})

// ---- links ----

const MOVE = item({
  id: 10,
  type: 'adviser_left_customer',
  firm_frn: '300',
  other_frn: '100',
  irn: 'EXM00042',
  network_frn: '900',
  network_name: 'Net 900',
  title: 'Ann Lee left Firm 100 (Obsidian customer) for Firm 300',
  title_parts: [
    { text: 'Ann Lee', irn: 'EXM00042' },
    { text: ' left ' },
    { text: 'Firm 100', frn: '100' },
    { text: ' (Obsidian customer) for ' },
    { text: 'Firm 300', frn: '300' },
  ],
})
const SWITCH = item({
  id: 11,
  type: 'firm_switched_network',
  firm_frn: '400',
  other_frn: '900',
  network_frn: '901',
  network_name: 'Net 901',
  title: 'Firm 400 switched from Net 900 to Net 901 (20 Nov 2026)',
  title_parts: [
    { text: 'Firm 400', frn: '400' },
    { text: ' switched from ' },
    { text: 'Net 900', frn: '900' },
    { text: ' to ' },
    { text: 'Net 901', frn: '901' },
    { text: ' (20 Nov 2026)' },
  ],
})
const TEAM = item({
  id: 12,
  type: 'team_move',
  firm_frn: '500',
  other_frn: '600',
  title: '3 advisers moved together from Firm 600 to Firm 500',
  title_parts: [
    { text: '3 advisers moved together from ' },
    { text: 'Firm 600', frn: '600' },
    { text: ' to ' },
    { text: 'Firm 500', frn: '500' },
  ],
  detail: 'Ann, Bo, Cy',
  detail_parts: [
    { text: 'Ann', irn: 'EXM00001' },
    { text: ', ' },
    { text: 'Bo', irn: 'EXM00002' },
    { text: ', ' },
    { text: 'Cy', irn: 'EXM00003' },
  ],
})
const EVENT = {
  ...ITEMS[3],
  title_parts: [
    { text: 'Sample Adviser Forum, ' },
    { text: 'Leeds', event: 7 },
    { text: ', 14 Jan: 34 prospects, 6 customers within 20 miles' },
  ],
}
// A permission gained by an AR: its network isn't in the text.
const PERMISSION = item({
  id: 13,
  type: 'new_permission',
  firm_frn: '700',
  network_frn: '902',
  network_name: 'Net 902',
  title: 'Firm 700 gained a new permission',
  title_parts: [{ text: 'Firm 700', frn: '700' }, { text: ' gained a new permission' }],
})
const LINKED = [MOVE, SWITCH, TEAM, EVENT, PERMISSION]

/** The FRNs and IRNs an item is about, and in its text. */
function mentioned(i: NotificationItem): { frns: string[]; irns: string[] } {
  const parts = [...(i.title_parts ?? []), ...(i.detail_parts ?? [])]
  const frns = new Set([i.firm_frn, i.other_frn, i.network_frn, ...parts.map((p) => p.frn)].filter((x): x is string => !!x))
  const irns = new Set([i.irn, ...parts.map((p) => p.irn)].filter((x): x is string => !!x))
  return { frns: [...frns], irns: [...irns] }
}

describe('links in notifications', () => {
  it('renders every FRN and IRN mentioned as a working link', () => {
    render(<Feed data={response({ items: LINKED })} today="2026-12-10" />)
    for (const i of LINKED) {
      const row = screen.getByText((_, el) => el?.tagName === 'LI' && el.textContent?.includes(i.title) === true)
      const hrefs = within(row)
        .getAllByRole('link')
        .map((a) => a.getAttribute('href')!)
      const { frns, irns } = mentioned(i)
      for (const frn of frns) {
        const href = `/firm/${frn}`
        expect(hrefs, `${i.type}: FRN ${frn}`).toContain(href)
        expect(matchRoute(href)).toEqual({ page: 'firm', frn })
      }
      for (const irn of irns) {
        const href = `/person/${irn}`
        expect(hrefs, `${i.type}: IRN ${irn}`).toContain(href)
        expect(matchRoute(href)).toEqual({ page: 'person', irn })
      }
      // Same tab: no target, no new window.
      for (const a of within(row).getAllByRole('link')) expect(a).not.toHaveAttribute('target')
    }
  })

  it('names are the links: firms (both in a move or switch), network, people, event town', () => {
    render(<Feed data={response({ items: LINKED })} today="2026-12-10" />)
    const href = (name: string) => screen.getAllByRole('link', { name }).map((a) => a.getAttribute('href'))
    expect(href('Ann Lee')).toEqual(['/person/EXM00042'])
    expect(href('Firm 100')).toEqual(['/firm/100'])
    expect(href('Firm 300')).toEqual(['/firm/300'])
    // In the switch, and as the move's network.
    expect(href('Net 900')).toEqual(['/firm/900', '/firm/900'])
    expect(href('Net 901')).toEqual(['/firm/901'])
    expect(href('Bo')).toEqual(['/person/EXM00002'])
    expect(href('Net 902')).toEqual(['/firm/902'])
    expect(href('Leeds')).toEqual(['/map?event=7&at=53.8000,-1.5000,9'])
  })

  it('a link opens in the same tab; Back returns with the filters and scroll position', async () => {
    window.history.replaceState(null, '', '/notifications?region=London')
    const scrollTo = vi.spyOn(window, 'scrollTo').mockImplementation(() => {})
    Object.defineProperty(window, 'scrollY', { value: 480, configurable: true })
    const { unmount } = render(<Feed data={response({ items: LINKED })} today="2026-12-10" />)
    expect(screen.getByRole('combobox', { name: 'Region' })).toHaveValue('London')
    fireEvent.click(screen.getByRole('link', { name: 'Firm 300' }))
    expect(window.location.pathname).toBe('/firm/300')
    unmount()

    const back = new Promise((resolve) => window.addEventListener('popstate', resolve, { once: true }))
    window.history.back()
    await back
    expect(window.location.pathname + window.location.search).toBe('/notifications?region=London')
    expect((window.history.state as Record<string, unknown>)[SCROLL_KEY]).toBe(480)
    scrollTo.mockClear()
    render(<Feed data={response({ items: LINKED })} today="2026-12-10" />)
    expect(screen.getByRole('combobox', { name: 'Region' })).toHaveValue('London')
    expect(scrollTo).toHaveBeenCalledWith(0, 480)
    Object.defineProperty(window, 'scrollY', { value: 0, configurable: true })
  })

  it('keeps the filters in the URL', () => {
    render(<Feed data={response()} today="2026-12-10" />)
    fireEvent.change(screen.getByRole('combobox', { name: 'Region' }), { target: { value: 'Wales' } })
    expect(window.location.search).toBe('?region=Wales')
    expect(screen.getByText('1 item, 1 unread')).toBeInTheDocument()
  })
})
