import { useCallback, useEffect, useRef, useState } from 'react'

/** Delay before a hover opens or changes the panel. */
export const OPEN_DELAY_MS = 120

type Pending = { kind: 'open'; key: string } | null

/**
 * The map's side panel: debounced on hover (so sweeping the mouse across the
 * map doesn't flicker), and sticky: leaving a firm or cluster keeps it
 * shown until another one is hovered, the map is clicked elsewhere, the
 * panel is closed or Escape is pressed. A click pins it (hovering then
 * doesn't change it) until Escape or close.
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
        if (p) cancel()
        return
      }
      schedule({ kind: 'open', key }, OPEN_DELAY_MS, () => {
        shownKey.current = key
        setContent(next)
      })
    },
    [cancel, schedule],
  )
  /** Pointer left it: a hover that hadn't opened yet is dropped; what's
   *  shown stays (sticky). */
  const leave = useCallback(() => {
    if (pending.current) cancel()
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

  // Escape closes (and unpins).
  const open = content !== null
  useEffect(() => {
    if (!open) return
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') close()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [open, close])

  useEffect(() => () => clearTimeout(timer.current), [])

  return { content, pinned, hover, leave, pin, close }
}
