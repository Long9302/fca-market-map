import type { PersonHit } from '../api/types'
import { firmPath, personPath } from '../router'
import { Link } from './Link'

/** People matching the search (FCA Register), each with their firms.
 *  Nothing without people (the seed version) or a query. */
export function PeopleResults({ q, people, total }: { q: string; people: PersonHit[] | undefined; total: number }) {
  if (!q || !people?.length) return null
  return (
    <section className="people-results" aria-label="People">
      <p className="count">
        <strong>{total.toLocaleString('en-GB')}</strong> {total === 1 ? 'person' : 'people'} matching “{q}”
        {total > people.length && <span className="muted small"> · first {people.length} shown</span>}
      </p>
      <ul className="people-list">
        {people.map((p) => (
          <li key={p.irn}>
            <Link href={personPath(p.irn)}>{p.name ?? p.irn}</Link>
            <span className="mono muted small"> {p.irn}</span>
            {p.status && <span className="muted small"> · {p.status}</span>}
            {p.firms.length > 0 && (
              <span className="small">
                {' · '}
                {p.firms.map((f, i) => (
                  <span key={f.frn}>
                    {i > 0 && ', '}
                    {f.name ? <Link href={firmPath(f.frn)}>{f.name}</Link> : <span className="mono">{f.frn}</span>}
                    {!f.current && <span className="muted"> (previous)</span>}
                  </span>
                ))}
              </span>
            )}
          </li>
        ))}
      </ul>
    </section>
  )
}
