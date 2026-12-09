import { useId, useState } from 'react'
import { CheckList, type CheckOption } from './CheckList'
import { matches } from './match'

interface Props {
  options: CheckOption[]
  counts: Record<string, number> | undefined
  selected: string[]
  onChange: (selected: string[]) => void
}

/** Network: a forgiving search (name or FRN) above the largest networks.
 *  Only networks with firms under the current filters are listed (and
 *  searched), plus any selected one, so it can always be unticked. Until the
 *  counts arrive, all are listed. */
export function NetworkFacet({ options, counts, selected, onChange }: Props) {
  const [text, setText] = useState('')
  const inputId = useId()
  const live = counts ? options.filter((o) => selected.includes(o.value) || (counts[o.value] ?? 0) > 0) : options
  const searching = text.trim() !== ''
  const found = searching
    ? live.filter((o) => selected.includes(o.value) || matches(text, o.label, o.value))
    : live

  return (
    <fieldset className="facet">
      <legend className="facet-title">
        Network
        {selected.length > 0 && (
          <button type="button" className="link-button" onClick={() => onChange([])} aria-label="Clear Network filter">
            clear
          </button>
        )}
      </legend>
      {live.length === 0 ? (
        <p className="muted small">No networks match these filters</p>
      ) : (
        <>
          <label htmlFor={inputId} className="visually-hidden">
            Find a network by name or FRN
          </label>
          <input
            id={inputId}
            type="search"
            className="facet-search"
            placeholder="Find network or FRN…"
            value={text}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => e.key === 'Escape' && setText('')}
            autoComplete="off"
            spellCheck={false}
          />
          {searching && found.length === selected.length && (
            <p className="muted small">No network matches “{text.trim()}”.</p>
          )}
          <div className="facet-scroll">
            <CheckList
              key={searching ? 'search' : 'top'}
              options={found}
              counts={counts}
              selected={selected}
              onChange={onChange}
              top={searching ? undefined : 8}
              label="Networks"
            />
          </div>
        </>
      )}
    </fieldset>
  )
}
