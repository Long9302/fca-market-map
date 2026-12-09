import { type ReactNode, type Ref, useEffect, useImperativeHandle, useRef, useState } from 'react'
import type { SearchResponse, SearchResult } from '../api/types'
import type { SortKey } from '../filters'
import { domainOf, linkTarget } from '../firm/urls'
import { type ResultsContext, withResults } from '../resultsContext'
import { firmPath, navigate } from '../router'
import { serviceLabel, titleCase } from '../text'
import { type ColumnId, type Density, OPTIONAL_COLUMNS, tableMinWidth } from './columns'
import { Link } from './Link'
import { fullStatus, liveStatus } from './statusShort'
import type { ListNav } from './SearchBox'

interface Props {
  data: SearchResponse
  nav: Ref<ListNav>
  /** The list's query string (search and filters), for the firm page. */
  search: string
  /** PageUp/PageDown: -1 or +1 page. */
  onPageStep: (delta: number) => void
  /** Optional columns to show, in menu order. */
  columns?: ColumnId[]
  density?: Density
  /** Current sort ("name", "-town", ...), and how to change it. Without
   *  onSort the headers are plain text. */
  sort?: string | null
  onSort?: (sort: string | null) => void
}

const TONE = { active: 'ok', closed: 'off', unknown: 'warn' } as const

/** Text on one line, cut with an ellipsis; the whole text in a tooltip. */
function Clip({ text, className }: { text: string | null | undefined; className?: string }) {
  if (!text?.trim()) return <span className="muted">—</span>
  return (
    <span className={className ? `clip ${className}` : 'clip'} title={text}>
      {text}
    </span>
  )
}

/** Header for a sortable column: a button cycling ascending → descending →
 *  default order. aria-sort says the current state. */
function SortHeader({ label, k, sort, onSort, className }: {
  label: string
  k: SortKey
  sort: string | null
  onSort?: (s: string | null) => void
  className?: string
}) {
  const dir = sort === k ? 'ascending' : sort === `-${k}` ? 'descending' : null
  if (!onSort) return <th scope="col" className={className}>{label}</th>
  const next = dir === null ? k : dir === 'ascending' ? `-${k}` : null
  const hint = next === null ? 'default order' : next.startsWith('-') ? 'Z to A' : 'A to Z'
  return (
    <th scope="col" className={className} aria-sort={dir ?? 'none'}>
      <button type="button" className="sort-button" onClick={() => onSort(next)} title={`Sort: ${hint}`}>
        {label}
        <span className="sort-arrow" aria-hidden="true">
          {dir === 'ascending' ? '▲' : dir === 'descending' ? '▼' : ''}
        </span>
      </button>
    </th>
  )
}

const INFERRED = 'seed_name_inferred'

/** The firm's network as a link (or plain text without an FRN), with a small
 *  "inferred" marker when the link was matched by name; null if none. */
const hasNetwork = (r: SearchResult) => Boolean(r.network_name || r.network_frn)

function NetworkLink({ r }: { r: SearchResult }) {
  if (!hasNetwork(r)) return null
  const name = r.network_name ?? `FRN ${r.network_frn}`
  const inferred = r.network_link_source === INFERRED
  const tip = `Network: ${name}${inferred ? " (inferred from the seed's network name, unconfirmed)" : ''}`
  return (
    <>
      {r.network_frn ? (
        <Link href={firmPath(r.network_frn)} tabIndex={-1} className="type-network" title={tip}>
          {name}
        </Link>
      ) : (
        <span className="type-network" title={tip}>{name}</span>
      )}
      {inferred && (
        <span className="inferred-mark" title="Inferred from the seed's network name, unconfirmed">
          inferred
        </span>
      )}
    </>
  )
}

/** Type column: "Directly authorised", "Network", or "Appointed rep. ·
 *  <network>" ("network unknown" when none is linked). */
function TypeCell({ r }: { r: SearchResult }) {
  if (r.type === 'Appointed Representative') {
    return (
      <span className="type-cell">
        <span className="type-kind" title="Appointed Representative">Appointed rep.</span>
        <span className="muted" aria-hidden="true"> · </span>
        {hasNetwork(r) ? <NetworkLink r={r} /> : <span className="muted">network unknown</span>}
      </span>
    )
  }
  return <Clip text={r.type} />
}

function optionalCell(id: ColumnId, r: SearchResult): ReactNode {
  switch (id) {
    case 'frn':
      return <span className="mono muted">{r.frn}</span>
    case 'network':
      return hasNetwork(r) ? (
        <span className="type-cell">
          <NetworkLink r={r} />
        </span>
      ) : (
        <span className="muted">—</span>
      )
    case 'postcode':
      return <Clip text={r.postcode} />
    case 'region':
      return <Clip text={r.region} />
    case 'district':
      return <Clip text={r.district} />
    case 'phone':
      return <Clip text={r.phone} />
    case 'website': {
      const target = r.website ? linkTarget(r.website, { bareDomain: true }) : null
      if (!target) return <Clip text={r.website} />
      return (
        <a className="clip" href={target.href} target="_blank" rel="noopener noreferrer" title={target.href} tabIndex={-1}>
          {domainOf(target.url)}
          <span className="visually-hidden"> (opens in a new tab)</span>
        </a>
      )
    }
    case 'services':
      // `?? []`: a server from before these fields existed sends none.
      return <Clip text={(r.services ?? []).map(serviceLabel).join(' · ')} />
    case 'headcount': {
      const v = r.employee_count_estimate
      if (v === null || v === '') return <span className="muted">—</span>
      return <span title="Seed estimate (third-party), not a client-facing count">{v}</span>
    }
  }
}

/** One page of search results. Up/Down move the selection (from the search
 *  box or the list itself), Enter opens the selected firm, PageUp/PageDown
 *  change page. Each firm link carries its place in the whole result set. */
export function ResultsList({ data, nav, search, onPageStep, columns = [], density = 'comfortable', sort = null, onSort }: Props) {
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
        className={`results results-${density}`}
        style={{ minWidth: tableMinWidth(columns) }}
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
            <SortHeader label="Name" k="name" sort={sort} onSort={onSort} className="col-name" />
            <SortHeader label="Town" k="town" sort={sort} onSort={onSort} className="col-town" />
            <th scope="col" className="col-type">Type</th>
            {OPTIONAL_COLUMNS.filter((c) => columns.includes(c.id)).map((c) =>
              c.id === 'network' ? (
                <SortHeader key={c.id} label="Network" k="network" sort={sort} onSort={onSort} className="col-network" />
              ) : (
                <th key={c.id} scope="col" className={`col-${c.id}`} title={c.label}>
                  {c.header}
                </th>
              ),
            )}
            <th scope="col" className="col-status">Status</th>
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
              columns={columns}
            />
          ))}
        </tbody>
      </table>
    </div>
  )
}

function ResultRow({ r, index, rowIndex, state, selected, onHover, columns }: {
  r: SearchResult
  index: number
  rowIndex: number
  state: unknown
  selected: boolean
  onHover: () => void
  columns: ColumnId[]
}) {
  const href = firmPath(r.frn)
  const town = r.town?.trim() ? titleCase(r.town.trim()) : null
  const status = fullStatus(r.status, r.active_state)
  const live = liveStatus(r.status, r.active_state)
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
        <Link href={href} state={state} tabIndex={-1} className="clip" title={r.name ?? undefined}>
          {r.name ?? 'Unnamed firm'}
        </Link>
        <span className="result-frn mono muted small">{r.frn}</span>
      </td>
      <td>
        <Clip text={town} />
      </td>
      <td>
        <TypeCell r={r} />
      </td>
      {OPTIONAL_COLUMNS.filter((c) => columns.includes(c.id)).map((c) => (
        <td key={c.id} className={`col-${c.id}`}>
          {optionalCell(c.id, r)}
        </td>
      ))}
      <td>
        <span className="dot-text clip" title={status}>
          <span className={`dot dot-${TONE[r.active_state]}`} aria-hidden="true" />
          <span>{live}</span>
          {live !== status && <span className="visually-hidden">: {status}</span>}
        </span>
      </td>
    </tr>
  )
}
