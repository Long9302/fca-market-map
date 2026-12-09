import { Section } from './Section'

const PENDING = 'Comes from the FCA Register once the API is available'

/** Fields we will only have once collection from the FCA Register runs. */
export function RegisterPlaceholders() {
  return (
    <Section title="From the FCA Register" className="panel-pending">
      <dl className="facts">
        <dt>Client-facing count</dt>
        <dd className="pending">{PENDING}</dd>
        <dt>People and roles</dt>
        <dd className="pending">{PENDING}</dd>
        <dt>Permissions</dt>
        <dd className="pending">{PENDING}</dd>
      </dl>
    </Section>
  )
}
