import { SizeValue, sizeOf } from '../size'
import { type ReactNode, type Ref, useEffect, useImperativeHandle, useRef, useState } from 'react'
import type { SearchResponse, SearchResult } from '../api/types'
import { effectiveSort } from '../filters'
import { type ResultsContext, withResults } from '../resultsContext'
import { firmPath, navigate } from '../router'
import { titleCase } from '../text'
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
  /** Current sort ("name", "-town", "advisers_desc", ...; null: relevance),
   *  and how to change it. Without onSort the headers are plain text. */
  sort?: string | null
  onSort?: (sort: string | null) => void
  /** Some firm has an adviser count: the Advisers header sorts. */
  hasAdvisers?: boolean
}

const TONE = { active: 'ok', unknown: 'warn' } as const

/** Text on one line, cut with an ellipsis; the whole text in a tooltip. */
function Clip({ text, className }: { text: string | null | undefined; className?: string }) {
  if (!text?.trim()) return <span className="muted">—</span>
  return (
    <span className={className ? `clip ${className}` : 'clip'} title={text}>
      {text}
    </span>
  )
}

/** Header for a sortable column: a button with an arrow for the direction.
 *  Name and Advisers toggle between their two directions (Advisers starts
 *  high to low); Location cycles A–Z → Z–A → default order. aria-sort says
 *  the current state. */
function SortHeader({ label, asc, desc, words, first = 'asc', cycle = false, sort, onSort, className, tip }: {
  label: string
  /** The sort values for each direction, e.g. "name" / "-name". */
  asc: string
  desc: string
  /** How each direction reads, e.g. ["A to Z", "Z to A"]. */
  words: [string, string]
  first?: 'asc' | 'desc'
  /** Third click back to the default order. */
  cycle?: boolean
  sort: string
  onSort?: (s: string | null) => void
  className?: string
  /** Hover text explaining the column. */
  tip?: string
}) {
  const dir = sort === asc ? 'ascending' : sort === desc ? 'descending' : null
  if (!onSort)
    return (
      <th scope="col" className={className} title={tip}>
        {label}
      </th>
    )
  const start = first === 'asc' ? asc : desc
  const next =
    dir === null ? start : cycle ? (dir === 'ascending' ? desc : null) : dir === 'ascending' ? desc : asc
  const hint = next === null ? 'default order' : next === asc ? words[0] : words[1]
  return (
    <th scope="col" className={className} aria-sort={dir ?? 'none'}>
      <button type="button" className="sort-button" onClick={() => onSort(next)} title={tip ? `${tip}\nSort: ${hint}` : `Sort: ${hint}`}>
        {label}
        <span className="sort-arrow" aria-hidden="true">
          {dir === 'ascending' ? '▲' : dir === 'descending' ? '▼' : ''}
        </span>
      </button>
    </th>
  )
}

const INFERRED = 'seed_name_inferred'

/** The Advisers heading's hover text: why counts are unconfirmed, said once
 *  rather than in every cell. */
export const ADVISERS_TIP = 'Counted from people with a customer-facing workplace on the FCA Register.'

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

/** Short types for the Type column only; the full words are used
 *  everywhere else (filters, firm page, map legend, CSV export). */
const TYPE_ABBR: Record<string, { abbr: string; full: string }> = {
  'Appointed Representative': { abbr: 'AR', full: 'Appointed representative' },
  'Directly authorised': { abbr: 'DA', full: 'Directly authorised' },
}

/** The key under the header, for the abbreviations in the Type column. */
export const TYPE_KEY = 'AR = appointed representative · DA = directly authorised'

const TypeAbbr = ({ type }: { type: string }) => (
  <abbr className="type-kind" title={TYPE_ABBR[type].full}>
    {TYPE_ABBR[type].abbr}
  </abbr>
)

/** Type column: "DA", "Network", or "AR · <network>" (just "AR" when no
 *  network is linked). AR and DA are <abbr>s with the full term. */
function TypeCell({ r }: { r: SearchResult }) {
  if (r.type === 'Directly authorised') return <TypeAbbr type={r.type} />
  if (r.type === 'Appointed Representative') {
    return (
      <span className="type-cell">
        <TypeAbbr type={r.type} />
        {hasNetwork(r) && (
          <>
            <span className="muted" aria-hidden="true"> · </span>
            <NetworkLink r={r} />
          </>
        )}
      </span>
    )
  }
  return <Clip text={r.type} />
}

function optionalCell(id: ColumnId, r: SearchResult): ReactNode {
  switch (id) {
    case 'postcode':
      return <Clip text={r.postcode} />
    case 'region':
      return <Clip text={r.region} />
    case 'district':
      return <Clip text={r.district} />
    case 'phone':
      return <Clip text={r.phone} />
    case 'advisers':
      return <SizeValue size={sizeOf(r.size, r.advisers)} noSource />
  }
}

/** One page of search results. Up/Down move the selection (from the search
 *  box or the list itself), Enter opens the selected firm, PageUp/PageDown
 *  change page. Each firm link carries its place in the whole result set. */
export function ResultsList({ data, nav, search, onPageStep, columns = [], density = 'comfortable', sort = null, onSort, hasAdvisers = false }: Props) {
  const current = effectiveSort(data.query ?? '', sort)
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
    <>
      <p className="muted small type-key">{TYPE_KEY}</p>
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
              <SortHeader label="Name" asc="name" desc="-name" words={['A to Z', 'Z to A']} sort={current} onSort={onSort} className="col-name" />
              <SortHeader label="Location" asc="town" desc="-town" words={['A to Z', 'Z to A']} cycle sort={current} onSort={onSort} className="col-town" />
              <th scope="col" className="col-type">Type</th>
              {OPTIONAL_COLUMNS.filter((c) => columns.includes(c.id)).map((c) =>
                c.id === 'advisers' ? (
                  <SortHeader
                    key={c.id}
                    label={c.header}
                    asc="advisers_asc"
                    desc="advisers_desc"
                    words={['low to high', 'high to low']}
                    first="desc"
                    sort={current}
                    onSort={hasAdvisers ? onSort : undefined}
                    className="col-advisers"
                    tip={ADVISERS_TIP}
                  />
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
    </>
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
