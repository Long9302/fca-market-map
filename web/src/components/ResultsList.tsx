import { type Ref, useEffect, useImperativeHandle, useRef, useState } from 'react'
import type { SearchResponse, SearchResult } from '../api/types'
import { type ResultsContext, withResults } from '../resultsContext'
import { firmPath, navigate } from '../router'
import { Link } from './Link'
import { StatusDot } from './StatusDot'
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
  const listRef = useRef<HTMLTableElement>(null)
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
    <div className="table-scroll">
      <table
        ref={listRef}
        className="results"
        role="grid"
        tabIndex={0}
        aria-label="Search results"
        aria-rowcount={data.total + 1}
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
        <thead>
          <tr aria-rowindex={1}>
            <th scope="col">Name</th>
            <th scope="col">FRN</th>
            <th scope="col">Town</th>
            <th scope="col">Postcode</th>
            <th scope="col">Type</th>
            <th scope="col">Status</th>
          </tr>
        </thead>
        <tbody>
          {results.map((r, i) => (
            <ResultRow
              key={r.frn}
              r={r}
              index={i}
              rowIndex={offset + i + 2}
              state={withResults(context(i))}
              selected={i === selected}
              onHover={() => setSelected(i)}
            />
          ))}
        </tbody>
      </table>
    </div>
  )
}

function ResultRow({ r, index, rowIndex, state, selected, onHover }: {
  r: SearchResult
  index: number
  rowIndex: number
  state: unknown
  selected: boolean
  onHover: () => void
}) {
  const href = firmPath(r.frn)
  return (
    <tr
      id={`result-${r.frn}`}
      data-index={index}
      aria-rowindex={rowIndex}
      aria-selected={selected}
      className={selected ? 'result result-selected' : 'result'}
      onMouseMove={selected ? undefined : onHover}
      // The whole row opens the firm; the name link handles its own clicks.
      onClick={(e) => {
        if (!(e.target as HTMLElement).closest('a')) navigate(href, { state })
      }}
    >
      <td className="result-name">
        <Link href={href} state={state} tabIndex={-1}>
          {r.name ?? 'Unnamed firm'}
        </Link>
      </td>
      <td className="mono muted">{r.frn}</td>
      <td>{r.town ?? <span className="muted">—</span>}</td>
      <td className="nowrap">{r.postcode ?? <span className="muted">—</span>}</td>
      <td>{r.type ?? <span className="muted">—</span>}</td>
      <td>
        <StatusDot label={r.status} state={r.active_state} />
      </td>
    </tr>
  )
}
