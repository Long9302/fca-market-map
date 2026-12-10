import { ApiError } from '../api/client'
import { usePerson } from '../api/hooks'
import type { Person, PersonFirm } from '../api/types'
import { Link } from '../components/Link'
import { Known, Row, Rows, Section } from '../firm/Section'
import { firmPath } from '../router'
import { longDate } from '../text'
import { NotFound } from './NotFound'

/** A person on the FCA Register: name, status, workplace location and the
 *  firms they are listed at (current, then previous). */
export function PersonPage({ irn }: { irn: string }) {
  const person = usePerson(irn)
  if (person.isError && person.error instanceof ApiError && person.error.status === 404) {
    return <NotFound what={`No person with IRN ${irn} in the data.`} />
  }
  return (
    <main className="page firm-page person-page">
      <article className="sheet">
        {person.isPending && <p className="state">Loading person {irn}…</p>}
        {person.isError && <p className="state error">Could not load person {irn}: {person.error.message}</p>}
        {person.data && <PersonDetails person={person.data} />}
      </article>
    </main>
  )
}

export function PersonDetails({ person }: { person: Person }) {
  const current = person.firms.filter((f) => f.current)
  const previous = person.firms.filter((f) => !f.current)
  const workplace = [person.workplace_firm, person.workplace_location].filter((s) => s?.trim()).join(', ')
  return (
    <>
      <header className="sheet-header">
        <h1>{person.name ?? person.irn}</h1>
        <p className="muted small sheet-frn">
          <span className="mono">IRN {person.irn}</span>
          {person.status && <span> · {person.status}</span>}
        </p>
      </header>
      <Section title="On the FCA Register">
        <Rows>
          <Row label="Status"><Known>{person.status}</Known></Row>
          <Row label="Workplace location">
            <Known>{workplace || null}</Known>
          </Row>
        </Rows>
      </Section>
      <Section title={`Current firms (${current.length})`}>
        <FirmList firms={current} label="Current firms" />
      </Section>
      {previous.length > 0 && (
        <Section title={`Previous firms (${previous.length})`}>
          <FirmList firms={previous} label="Previous firms" />
        </Section>
      )}
    </>
  )
}

function FirmList({ firms, label }: { firms: PersonFirm[]; label: string }) {
  if (firms.length === 0) return <p className="muted small">None listed.</p>
  return (
    <ul className="person-firms" aria-label={label}>
      {firms.map((f) => {
        const dates = [f.effective_from && `from ${longDate(f.effective_from)}`, f.effective_to && `to ${longDate(f.effective_to)}`]
          .filter(Boolean)
          .join(' ')
        return (
          <li key={f.frn}>
            {f.loaded ? <Link href={firmPath(f.frn)}>{f.name ?? `FRN ${f.frn}`}</Link> : <span>{f.name ?? `FRN ${f.frn}`}</span>}
            <span className="mono muted small"> {f.frn}</span>
            {!f.loaded && <span className="muted small"> · not in the map's scope</span>}
            {f.status && <span className="muted small"> · {f.status}</span>}
            {f.customer_facing && <span className="muted small"> · customer-facing (unconfirmed)</span>}
            {dates && <span className="muted small"> · {dates}</span>}
          </li>
        )
      })}
    </ul>
  )
}
