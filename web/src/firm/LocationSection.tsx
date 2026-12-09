import type { Firm } from '../api/types'
import { Dot } from '../components/StatusDot'
import { Row, Rows, Section, Known } from './Section'

export function LocationSection({ firm }: { firm: Firm }) {
  return (
    <Section title="Location">
      <Rows>
        <Row label="Region"><Known>{firm.region}</Known></Row>
        <Row label="District"><Known>{firm.district}</Known></Row>
        <Row label="On map">
          {firm.has_location ? (
            <span>
              Yes{' '}
              <span className="muted mono small">
                {firm.latitude?.toFixed(4)}, {firm.longitude?.toFixed(4)}
              </span>
            </span>
          ) : (
            <Dot tone="warn">Not on map (no usable postcode)</Dot>
          )}
        </Row>
      </Rows>
    </Section>
  )
}
