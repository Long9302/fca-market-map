// Read and muted notifications, remembered in localStorage (where allowed)
// and shared by the sidebar badge and the Notifications page.
import { useSyncExternalStore } from 'react'
import type { NotificationItem } from '../api/types'

export const STORAGE_KEY = 'notifications-state'

export interface ReadState {
  /** Keys (see itemKey) of items marked read. */
  read: string[]
  /** Types the user muted: hidden from the feed and the badge. */
  muted: string[]
}

const EMPTY: ReadState = { read: [], muted: [] }

/** A key that stays the same across rebuilds (row ids don't). */
export function itemKey(i: NotificationItem): string {
  return [i.type, i.date, i.firm_frn ?? '', i.other_frn ?? '', i.irn ?? '', i.event?.id ?? ''].join('|')
}

const strings = (v: unknown): string[] =>
  Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : []

/** The saved state; empty if there is none, it's unreadable or storage is blocked. */
export function load(): ReadState {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY)
    if (!raw) return EMPTY
    const v = JSON.parse(raw) as Partial<ReadState>
    return { read: strings(v?.read), muted: strings(v?.muted) }
  } catch {
    return EMPTY
  }
}

function save(s: ReadState) {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(s))
  } catch {
    // Private mode or full: kept for this page only.
  }
}

// ---- a tiny store, so the badge and the page agree ----

let current: ReadState | null = null
const listeners = new Set<() => void>()

function get(): ReadState {
  if (current === null) current = load()
  return current
}

function set(next: ReadState) {
  current = next
  save(next)
  for (const l of listeners) l()
}

function subscribe(cb: () => void) {
  listeners.add(cb)
  // Another tab changed it.
  const onStorage = (e: StorageEvent) => {
    if (e.key === STORAGE_KEY) {
      current = load()
      cb()
    }
  }
  window.addEventListener('storage', onStorage)
  return () => {
    listeners.delete(cb)
    window.removeEventListener('storage', onStorage)
  }
}

export function useReadState(): ReadState {
  return useSyncExternalStore(subscribe, get, get)
}

/** For tests: forget the cached state (read it from storage again). */
export function resetForTests() {
  current = null
}

// ---- pure updates ----

export function withRead(s: ReadState, keys: string[]): ReadState {
  const read = new Set(s.read)
  for (const k of keys) read.add(k)
  return { ...s, read: [...read] }
}

export function withMuted(s: ReadState, type: string, muted: boolean): ReadState {
  const set = new Set(s.muted)
  if (muted) set.add(type)
  else set.delete(type)
  return { ...s, muted: [...set] }
}

/** Unread items of types that aren't muted. */
export function unreadCount(items: NotificationItem[], s: ReadState): number {
  const read = new Set(s.read)
  const muted = new Set(s.muted)
  return items.filter((i) => !muted.has(i.type) && !read.has(itemKey(i))).length
}

/** Drop read keys for items no longer in the feed, so storage doesn't grow. */
export function prune(s: ReadState, items: NotificationItem[]): ReadState {
  const keys = new Set(items.map(itemKey))
  const read = s.read.filter((k) => keys.has(k))
  return read.length === s.read.length ? s : { ...s, read }
}

// ---- actions ----

export const markRead = (keys: string[]) => set(withRead(get(), keys))
export const setMuted = (type: string, muted: boolean) => set(withMuted(get(), type, muted))
export const pruneTo = (items: NotificationItem[]) => {
  const next = prune(get(), items)
  if (next !== get()) set(next)
}
