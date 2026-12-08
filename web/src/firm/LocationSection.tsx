import type { Firm } from '../api/types'
import { Row, Section } from './Section'

export function LocationSection({ firm }: { firm: Firm }) {
  return (
    <Section title="Location">
      <dl className="facts">
        <Row label="Region">{firm.region ?? '—'}</Row>
        <Row label="Postcode">{firm.postcode ?? '—'}</Row>
        <Row label="Map">
          {firm.has_location ? (
            <span>
              On map{' '}
              <span className="muted mono small">
                {firm.latitude?.toFixed(4)}, {firm.longitude?.toFixed(4)}
              </span>
            </span>
          ) : (
            <span className="badge badge-unknown">Not on map</span>
          )}
        </Row>
      </dl>
    </Section>
  )
}
