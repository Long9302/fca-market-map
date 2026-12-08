import type { SeedEstimates } from '../api/types'
import { Row, Section } from './Section'

/** Third-party seed estimates: kept apart from FCA data. */
export function SeedEstimatesSection({ seed }: { seed: SeedEstimates | null }) {
  return (
    <Section title="Seed estimates (not FCA data)" className="card-seed">
      {seed === null ? (
        <p className="muted">No seed estimates for this firm.</p>
      ) : (
        <>
          <dl className="facts">
            <Row label="Headcount (estimate)">{seed.employee_count_estimate ?? '—'}</Row>
            <Row label="Year founded">{seed.year_founded ?? '—'}</Row>
            <Row label="LinkedIn">{seed.linkedin ? <LinkedIn url={seed.linkedin} /> : '—'}</Row>
          </dl>
          <p className="muted small">{seed.note}</p>
        </>
      )}
    </Section>
  )
}

function LinkedIn({ url }: { url: string }) {
  const href = /^https?:\/\//i.test(url) ? url : `https://${url}`
  return /^https?:\/\/([a-z0-9-]+\.)*linkedin\.com\//i.test(href) ? (
    <a href={href} target="_blank" rel="noopener noreferrer nofollow" className="external">
      {url}
    </a>
  ) : (
    <>{url}</>
  )
}
