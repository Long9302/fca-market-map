import { useCallback, useEffect, useRef, useState } from 'react'

/** Delay before a hover opens or changes the panel, and before leaving closes it. */
export const OPEN_DELAY_MS = 120
export const CLOSE_DELAY_MS = 250

type Pending = { kind: 'open'; key: string } | { kind: 'close' } | null

/**
 * The map's side panel: debounced on hover (so sweeping the mouse across the
 * map doesn't flicker), pinned on click until Escape or close.
 *
 * Pointer moves repeat the same request many times a second; a repeat of a
 * pending request (same key) doesn't restart its timer.
 */
export function useHoverPanel<T>() {
  const [content, setContent] = useState<T | null>(null)
  const [pinned, setPinned] = useState(false)
  const pinnedRef = useRef(false)
  const shownKey = useRef<string | null>(null)
  const pending = useRef<Pending>(null)
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)

  const cancel = useCallback(() => {
    clearTimeout(timer.current)
    pending.current = null
  }, [])
  const schedule = useCallback((p: NonNullable<Pending>, ms: number, fn: () => void) => {
    clearTimeout(timer.current)
    pending.current = p
    timer.current = setTimeout(() => {
      pending.current = null
      fn()
    }, ms)
  }, [])

  /** Pointer is over something (identified by `key`): show it after a short pause. */
  const hover = useCallback(
    (next: T, key: string) => {
      if (pinnedRef.current) return
      const p = pending.current
      if (p?.kind === 'open' && p.key === key) return
      if (shownKey.current === key) {
        if (p?.kind === 'close') cancel()
        return
      }
      schedule({ kind: 'open', key }, OPEN_DELAY_MS, () => {
        shownKey.current = key
        setContent(next)
      })
    },
    [cancel, schedule],
  )
  /** Pointer left it: close after a pause, so moving into the panel keeps it. */
  const leave = useCallback(() => {
    if (pinnedRef.current) return
    if (pending.current?.kind === 'close') return
    if (shownKey.current === null) {
      cancel()
      return
    }
    schedule({ kind: 'close' }, CLOSE_DELAY_MS, () => {
      shownKey.current = null
      setContent(null)
    })
  }, [cancel, schedule])
  /** Pointer is over the panel itself: keep it open. */
  const hold = useCallback(() => {
    if (pending.current?.kind === 'close') cancel()
  }, [cancel])

  const pin = useCallback(
    (next: T, key: string) => {
      cancel()
      pinnedRef.current = true
      shownKey.current = key
      setPinned(true)
      setContent(next)
    },
    [cancel],
  )
  const close = useCallback(() => {
    cancel()
    pinnedRef.current = false
    shownKey.current = null
    setPinned(false)
    setContent(null)
  }, [cancel])

  // Escape unpins (and closes).
  useEffect(() => {
    if (!pinned) return
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') close()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [pinned, close])

  useEffect(() => () => clearTimeout(timer.current), [])

  return { content, pinned, hover, leave, hold, pin, close }
}
