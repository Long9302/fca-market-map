import type { Contact } from '../api/types'
import { NamedLink } from './NamedLink'
import { domainOf } from './urls'
import { NotKnown, Row, Rows, Section, Known } from './Section'

/** Address lines, adding town and postcode only when the lines lack them. */
function address(c: Contact): string | null {
  const lines = c.address_lines ?? ''
  const has = (part: string | null) => part && lines.toLowerCase().includes(part.toLowerCase())
  const parts = [lines, has(c.town) ? null : c.town, has(c.postcode) ? null : c.postcode]
  return parts.filter(Boolean).join(', ') || null
}

function ContactRows({ c, firmName }: { c: Contact; firmName: string | null }) {
  return (
    <Rows>
      <Row label="Phone">{c.phone?.trim() ? <a href={`tel:${c.phone.replace(/\s+/g, '')}`}>{c.phone}</a> : <NotKnown />}</Row>
      <Row label="Website">
        {c.website?.trim() ? (
          <NamedLink raw={c.website} label={(u) => firmName ?? domainOf(u)} sub={domainOf} bareDomain />
        ) : (
          <NotKnown />
        )}
      </Row>
      <Row label="Email">{c.email?.trim() ? <a href={`mailto:${c.email}`}>{c.email}</a> : <NotKnown />}</Row>
      <Row label="Address"><Known>{address(c)}</Known></Row>
      {c.contact_name && <Row label="Contact">{c.contact_name}</Row>}
    </Rows>
  )
}

const EMPTY: Contact = {
  address_type: null,
  address_lines: null,
  town: null,
  postcode: null,
  phone: null,
  email: null,
  website: null,
  contact_name: null,
}

export function ContactSection({ contacts, firmName }: { contacts: Contact[]; firmName: string | null }) {
  const [first = EMPTY, ...rest] = contacts
  return (
    <>
      <Section title="Contact">
        <ContactRows c={first} firmName={firmName} />
      </Section>
      {rest.map((c, i) => (
        <Section key={i} title={rest.length > 1 ? `Other contact ${i + 1}` : 'Other contact'}>
          <ContactRows c={c} firmName={firmName} />
        </Section>
      ))}
    </>
  )
}
