import { type Ref, useEffect, useImperativeHandle, useRef, useState } from 'react'
import type { SearchResponse, SearchResult } from '../api/types'
import { type ResultsContext, withResults } from '../resultsContext'
import { firmPath, navigate } from '../router'
import { Link } from './Link'
import { ActiveBadge } from './Badges'
import type { ListNav } from './SearchBox'

interface Props {
  data: SearchResponse
  nav: Ref<ListNav>
  /** The list's query string (search and filters), for the firm page. */
  search: string
  /** PageUp/PageDown: -1 or +1 page. */
  onPageStep: (delta: number) => void
}

/** One page of search results. Up/Down move the selection (from the search
 *  box or the list itself), Enter opens the selected firm, PageUp/PageDown
 *  change page. Each firm link carries its place in the whole result set. */
export function ResultsList({ data, nav, search, onPageStep }: Props) {
  const [selected, setSelected] = useState(-1)
  const listRef = useRef<HTMLOListElement>(null)
  const results = data.results

  const move = (delta: number) =>
    setSelected((i) => Math.max(0, Math.min(results.length - 1, i < 0 && delta < 0 ? 0 : i + delta)))
  const offset = (data.page - 1) * data.page_size
  const context = (i: number): ResultsContext => ({ search, index: offset + i, total: data.total })
  const open = () => {
    const i = results[selected] ? selected : results.length === 1 ? 0 : -1
    if (i >= 0) navigate(firmPath(results[i].frn), { state: withResults(context(i)) })
  }
  useImperativeHandle(nav, () => ({ move, open }))

  useEffect(() => {
    listRef.current
      ?.querySelector<HTMLElement>(`[data-index="${selected}"]`)
      ?.scrollIntoView({ block: 'nearest' })
  }, [selected])

  return (
    <ol
      ref={listRef}
      className="results"
      tabIndex={0}
      aria-label="Search results"
      aria-activedescendant={selected >= 0 ? `result-${results[selected]?.frn}` : undefined}
      onKeyDown={(e) => {
        if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
          e.preventDefault()
          move(e.key === 'ArrowDown' ? 1 : -1)
        } else if (e.key === 'Enter') {
          e.preventDefault()
          open()
        } else if (e.key === 'PageDown' || e.key === 'PageUp') {
          e.preventDefault()
          onPageStep(e.key === 'PageDown' ? 1 : -1)
        }
      }}
    >
      {results.map((r, i) => (
        <ResultRow
          key={r.frn}
          r={r}
          index={i}
          state={withResults(context(i))}
          selected={i === selected}
          onHover={() => setSelected(i)}
        />
      ))}
    </ol>
  )
}

function ResultRow({ r, index, state, selected, onHover }: {
  r: SearchResult
  index: number
  state: unknown
  selected: boolean
  onHover: () => void
}) {
  const place = [r.town, r.postcode].filter(Boolean).join(', ')
  return (
    <li
      id={`result-${r.frn}`}
      data-index={index}
      className={selected ? 'result result-selected' : 'result'}
      aria-selected={selected}
      onMouseMove={selected ? undefined : onHover}
    >
      <Link href={firmPath(r.frn)} state={state} className="result-link" tabIndex={-1}>
        <span className="result-main">
          <span className="result-name">{r.name ?? 'Unnamed firm'}</span>
          <ActiveBadge state={r.active_state} />
        </span>
        <span className="result-meta">
          <span className="mono">FRN {r.frn}</span>
          {place && <span>{place}</span>}
          {r.type && <span>{r.type}</span>}
          {r.status && r.status !== r.type && <span className="muted">{r.status}</span>}
        </span>
      </Link>
    </li>
  )
}
