import { fmt } from '../text'
import { niceMax } from './format'
import { ChartHead } from './ChartHead'
import { pct } from './palette'

export interface ParetoItem {
  key: string
  label: string
  value: number
  /** Running share of the whole, 0–1, after this item. */
  cumulative: number
  onSelect?: () => void
  selected?: boolean
}

interface Props {
  title: string
  subtitle: string
  items: ParetoItem[]
  /** What the bars count, e.g. "ARs". */
  unit: string
  actionHint?: string
}

const W = 480
const H = 190
const M = { top: 12, right: 40, bottom: 22, left: 40 }

/** Ranked bars (left axis, count) with a line for the cumulative share
 *  (right axis, %). Bars are numbered; the list under the chart names each
 *  one with its count and running share, and is also how to pick one by
 *  keyboard. */
export function Pareto({ title, subtitle, items, unit, actionHint }: Props) {
  const plotW = W - M.left - M.right
  const plotH = H - M.top - M.bottom
  const max = niceMax(Math.max(1, ...items.map((i) => i.value)))
  const step = plotW / Math.max(items.length, 1)
  const barW = Math.min(28, step * 0.6)
  const x = (i: number) => M.left + step * i + step / 2
  const yCount = (v: number) => M.top + plotH - (v / max) * plotH
  const yShare = (s: number) => M.top + plotH - s * plotH
  const line = items.map((it, i) => `${i ? 'L' : 'M'}${x(i)},${yShare(it.cumulative)}`).join(' ')

  return (
    <figure className="panel chart">
      <ChartHead title={title} subtitle={subtitle} />
      {items.length === 0 ? (
        <p className="muted small">None for these filters.</p>
      ) : (
        <>
          <div className="pareto-legend" aria-hidden="true">
            <span><span className="legend-swatch" style={{ background: 'var(--accent)' }} /> {unit} per network (left)</span>
            <span><span className="legend-line" /> Cumulative share of linked ARs (right, %)</span>
          </div>
          <svg className="pareto" viewBox={`0 0 ${W} ${H}`} role="img" aria-label={`${title}: ${items.map((it, i) => `${i + 1}. ${it.label} ${fmt(it.value)} ${unit}, cumulative ${pct(it.cumulative)}`).join('; ')}`}>
            {[0, 0.5, 1].map((t) => (
              <g key={t}>
                <line className="grid" x1={M.left} x2={W - M.right} y1={yShare(t)} y2={yShare(t)} />
                <text className="axis" x={M.left - 6} y={yShare(t)} textAnchor="end" dominantBaseline="middle">
                  {fmt(Math.round(max * t))}
                </text>
                <text className="axis" x={W - M.right + 6} y={yShare(t)} dominantBaseline="middle">
                  {Math.round(t * 100)}%
                </text>
              </g>
            ))}
            {items.map((it, i) => {
              const top = yCount(it.value)
              const h = Math.max(1, M.top + plotH - top)
              return (
                <g
                  key={it.key}
                  className={it.onSelect ? (it.selected ? 'pareto-bar clickable selected' : 'pareto-bar clickable') : 'pareto-bar'}
                  onClick={it.onSelect}
                >
                  <title>{`${i + 1}. ${it.label}: ${fmt(it.value)} ${unit} · cumulative ${pct(it.cumulative)}${it.onSelect && actionHint ? ` · ${actionHint}` : ''}`}</title>
                  {/* Hit area: the whole column. */}
                  <rect x={x(i) - step / 2} y={M.top} width={step} height={plotH} fill="transparent" />
                  <path d={roundedTop(x(i) - barW / 2, top, barW, h, Math.min(4, barW / 2, h))} className="pareto-fill" />
                  <text className="axis" x={x(i)} y={H - 6} textAnchor="middle">
                    {i + 1}
                  </text>
                </g>
              )
            })}
            <path d={line} className="pareto-line" />
            {items.map((it, i) => (
              <circle key={it.key} className="pareto-dot" cx={x(i)} cy={yShare(it.cumulative)} r={4} />
            ))}
          </svg>
          <ol className="pareto-key">
            {items.map((it, i) => {
              const text = `${fmt(it.value)} · ${pct(it.cumulative)}`
              const body = (
                <>
                  <span className="pareto-rank">{i + 1}</span>
                  <span className="bar-label">{it.label}</span>
                  <span className="bar-value">{text}</span>
                </>
              )
              return (
                <li key={it.key}>
                  {it.onSelect ? (
                    <button
                      type="button"
                      className={it.selected ? 'pareto-row bar-button bar-selected' : 'pareto-row bar-button'}
                      onClick={it.onSelect}
                      aria-pressed={it.selected}
                      aria-label={`${it.label}: ${fmt(it.value)} ${unit}, cumulative ${pct(it.cumulative)}${actionHint ? `. ${actionHint}` : ''}`}
                    >
                      {body}
                    </button>
                  ) : (
                    <div className="pareto-row">{body}</div>
                  )}
                </li>
              )
            })}
          </ol>
        </>
      )}
    </figure>
  )
}

/** A bar with its top corners rounded and its base square on the axis. */
function roundedTop(x: number, y: number, w: number, h: number, r: number): string {
  return `M${x},${y + h} V${y + r} Q${x},${y} ${x + r},${y} H${x + w - r} Q${x + w},${y} ${x + w},${y + r} V${y + h} Z`
}

