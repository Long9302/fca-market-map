import { fmt } from '../text'
import { ChartHead } from './ChartHead'
import { Legend } from './Legend'
import { TYPE_SERIES, pct } from './palette'

/** Market structure: one 100% bar split by firm type, with a legend giving
 *  each type's count and share. Types outside the three show as "Other". */
export function StructureBar({ byType, total }: { byType: { type: string | null; count: number }[]; total: number }) {
  const known = new Set(TYPE_SERIES.map((s) => s.key))
  const other = byType.filter((t) => !t.type || !known.has(t.type)).reduce((n, t) => n + t.count, 0)
  const parts = [
    ...TYPE_SERIES.map((s) => ({ ...s, count: byType.find((t) => t.type === s.key)?.count ?? 0 })),
    ...(other ? [{ key: 'other', label: 'Other or not known', color: 'var(--band-unknown)', count: other }] : []),
  ]
  const share = (n: number) => (total ? n / total : 0)
  return (
    <figure className="panel chart">
      <ChartHead title="Market structure" subtitle={`${fmt(total)} firms by type`} />
      {total === 0 ? (
        <p className="muted small">None for these filters.</p>
      ) : (
        <>
          <div className="stack stack-tall" role="img" aria-label={parts.map((p) => `${p.label} ${fmt(p.count)} (${pct(share(p.count))})`).join(', ')}>
            {parts
              .filter((p) => p.count > 0)
              .map((p) => (
                <span
                  key={p.key}
                  className="stack-seg"
                  style={{ flexGrow: p.count, background: p.color }}
                  title={`${p.label}: ${fmt(p.count)} (${pct(share(p.count))})`}
                />
              ))}
          </div>
          <Legend items={parts.map((p) => ({ ...p, text: `${fmt(p.count)} · ${pct(share(p.count))}` }))} />
        </>
      )}
    </figure>
  )
}
