import { type Ref, useEffect, useImperativeHandle, useRef, useState } from 'react'
import type { SearchResponse, SearchResult } from '../api/types'
import { firmPath, navigate } from '../router'
import { Link } from './Link'
import { ActiveBadge } from './Badges'
import type { ListNav } from './SearchBox'

interface Props {
  data: SearchResponse
  nav: Ref<ListNav>
}

/** Search results. Up/Down move the selection (from the search box or the
 *  list itself), Enter opens the selected firm. */
export function ResultsList({ data, nav }: Props) {
  const [selected, setSelected] = useState(-1)
  const listRef = useRef<HTMLOListElement>(null)
  const results = data.results

  const move = (delta: number) =>
    setSelected((i) => Math.max(0, Math.min(results.length - 1, i < 0 && delta < 0 ? 0 : i + delta)))
  const open = () => {
    const r = results[selected] ?? (results.length === 1 ? results[0] : undefined)
    if (r) navigate(firmPath(r.frn))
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
        }
      }}
    >
      {results.map((r, i) => (
        <ResultRow key={r.frn} r={r} index={i} selected={i === selected} onHover={() => setSelected(i)} />
      ))}
    </ol>
  )
}

function ResultRow({ r, index, selected, onHover }: {
  r: SearchResult
  index: number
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
      <Link href={firmPath(r.frn)} className="result-link" tabIndex={-1}>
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
