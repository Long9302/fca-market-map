export interface Bar {
  key: string
  label: string
  value: number
  /** Shown instead of the value, e.g. "62%". */
  valueText?: string
  /** Set to make the bar a button (applies a filter). */
  onSelect?: () => void
  selected?: boolean
}

interface Props {
  title: string
  bars: Bar[]
  /** Bar length is value / max; defaults to the largest value. */
  max?: number
  /** For screen readers: what clicking a bar does. */
  actionHint?: string
}

/** A horizontal bar chart in plain HTML: one series, so one colour and no
 *  legend; every bar is direct-labelled with its value, which also makes it
 *  its own table view. */
export function Bars({ title, bars, max, actionHint }: Props) {
  const top = max ?? Math.max(1, ...bars.map((b) => b.value))
  return (
    <figure className="panel bars">
      <figcaption className="panel-title">{title}</figcaption>
      {bars.length === 0 ? (
        <p className="muted small">None for these filters.</p>
      ) : (
        <ul className="bars-list">
          {bars.map((b) => {
            const pct = `${Math.max(0, Math.min(100, (b.value / top) * 100))}%`
            const shown = b.valueText ?? b.value.toLocaleString('en-GB')
            const body = (
              <>
                <span className="bar-label">{b.label}</span>
                <span className="bar-track" aria-hidden="true">
                  <span className="bar-fill" style={{ width: pct }} />
                </span>
                <span className="bar-value">{shown}</span>
              </>
            )
            return (
              <li key={b.key}>
                {b.onSelect ? (
                  <button
                    type="button"
                    className={b.selected ? 'bar bar-button bar-selected' : 'bar bar-button'}
                    onClick={b.onSelect}
                    aria-pressed={b.selected}
                    aria-label={`${b.label}: ${shown}${actionHint ? `. ${actionHint}` : ''}`}
                    title={`${b.label}: ${shown}${actionHint ? ` · ${actionHint}` : ''}`}
                  >
                    {body}
                  </button>
                ) : (
                  <div className="bar" title={`${b.label}: ${shown}`}>
                    {body}
                  </div>
                )}
              </li>
            )
          })}
        </ul>
      )}
    </figure>
  )
}
