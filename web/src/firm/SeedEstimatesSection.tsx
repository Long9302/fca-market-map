import type { SeedEstimates } from '../api/types'
import { NamedLink } from './NamedLink'
import { shortUrl } from './urls'
import { NotKnown, Row, Rows, Section } from './Section'

/** Third-party seed data, kept apart from FCA data. The seed's headcount
 *  and year founded are unreliable and never shown. */
export function SeedEstimatesSection({ seed, firmName }: { seed: SeedEstimates | null; firmName: string | null }) {
  return (
    <Section title="Seed data · may be wrong">
      <Rows>
        <Row label="LinkedIn">
          {seed?.linkedin?.trim() ? <LinkedIn url={seed.linkedin} firmName={firmName} /> : <NotKnown />}
        </Row>
      </Rows>
      <p className="muted small sheet-note">
        Website and LinkedIn were matched by name in the seed and may belong to a different company.
      </p>
      {seed?.note && <p className="muted small sheet-note">{seed.note}</p>}
    </Section>
  )
}

/** A LinkedIn link, only when the URL is http(s) on linkedin.com; otherwise plain text. */
function LinkedIn({ url, firmName }: { url: string; firmName: string | null }) {
  const onLinkedIn = /^https?:\/\/([a-z0-9-]+\.)*linkedin\.com(\/|$)/i.test(url.trim())
  if (!onLinkedIn) return <span className="named-link-plain">{url}</span>
  return <NamedLink raw={url} label={() => `${firmName ?? 'This firm'} on LinkedIn`} sub={shortUrl} />
}
