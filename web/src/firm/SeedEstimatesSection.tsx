import type { SeedEstimates } from '../api/types'
import { NamedLink } from './NamedLink'
import { shortUrl } from './urls'
import { NotAvailable, Row, Section } from './Section'

/** Third-party seed estimates: kept apart from FCA data. */
export function SeedEstimatesSection({ seed, firmName }: { seed: SeedEstimates | null; firmName: string | null }) {
  return (
    <Section title="Seed estimates (not FCA data)" className="card-seed">
      {seed === null ? (
        <p className="muted">No seed estimates for this firm.</p>
      ) : (
        <>
          <dl className="facts">
            <Row label="Headcount (estimate)">{seed.employee_count_estimate ?? '—'}</Row>
            <Row label="Year founded">{seed.year_founded ?? '—'}</Row>
            <Row label="LinkedIn">{seed.linkedin?.trim() ? <LinkedIn url={seed.linkedin} firmName={firmName} /> : <NotAvailable />}</Row>
          </dl>
          <p className="muted small">{seed.note}</p>
          <p className="muted small">
            Website and LinkedIn were matched by name in the seed and may belong to a different company.
          </p>
        </>
      )}
    </Section>
  )
}

/** A LinkedIn link, only when the URL is http(s) on linkedin.com; otherwise plain text. */
function LinkedIn({ url, firmName }: { url: string; firmName: string | null }) {
  const onLinkedIn = /^https?:\/\/([a-z0-9-]+\.)*linkedin\.com(\/|$)/i.test(url.trim())
  if (!onLinkedIn) return <span className="named-link-plain">{url}</span>
  return <NamedLink raw={url} label={() => `${firmName ?? 'This firm'} on LinkedIn`} sub={shortUrl} />
}
