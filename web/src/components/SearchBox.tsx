import { type KeyboardEvent, type RefObject, useEffect, useRef, useState } from 'react'
import { useDebounced } from '../useDebounced'

/** Arrow/Enter handling supplied by the results list. */
export interface ListNav {
  move: (delta: number) => void
  open: () => void
}

interface Props {
  /** The query currently in the URL. */
  value: string
  /** Called with the debounced text (about 200 ms after typing stops). */
  onSearch: (q: string) => void
  nav: RefObject<ListNav | null>
}

export function SearchBox({ value, onSearch, nav }: Props) {
  const [text, setText] = useState(value)
  const debounced = useDebounced(text, 200)
  const input = useRef<HTMLInputElement>(null)

  // URL changed from outside (back button, link): show it. When the change
  // came from our own search, the box already holds that text, perhaps with
  // a trailing space the user is still typing after; leave it alone.
  const [shown, setShown] = useState(value)
  if (value !== shown) {
    setShown(value)
    if (value !== text.trim()) setText(value)
  }

  // Only typing (a new debounced value) triggers a search, not URL changes.
  const latest = useRef({ value, onSearch })
  useEffect(() => {
    latest.current = { value, onSearch }
  })
  useEffect(() => {
    const { value, onSearch } = latest.current
    if (debounced.trim() !== value) onSearch(debounced.trim())
  }, [debounced])

  // "/" focuses the search box from anywhere.
  useEffect(() => {
    const onKey = (e: globalThis.KeyboardEvent) => {
      const t = e.target as HTMLElement
      if (e.key === '/' && !/^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName)) {
        e.preventDefault()
        input.current?.focus()
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault()
      nav.current?.move(e.key === 'ArrowDown' ? 1 : -1)
    } else if (e.key === 'Enter') {
      e.preventDefault()
      // Search now rather than waiting for the debounce, then open.
      if (text.trim() !== value) onSearch(text.trim())
      else nav.current?.open()
    } else if (e.key === 'Escape' && text) {
      setText('')
    }
  }

  return (
    <div className="searchbox">
      <input
        ref={input}
        type="search"
        placeholder="Search firm name, FRN, postcode or location  ( / )"
        aria-label="Search firms"
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={onKeyDown}
        autoComplete="off"
        spellCheck={false}
      />
    </div>
  )
}
