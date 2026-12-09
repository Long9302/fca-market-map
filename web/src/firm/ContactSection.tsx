import type { Contact } from '../api/types'
import { NamedLink } from './NamedLink'
import { domainOf } from './urls'
import { NotAvailable, Row, Section } from './Section'

/** Address lines, adding town and postcode only when the lines lack them. */
function address(c: Contact): string | null {
  const lines = c.address_lines ?? ''
  const has = (part: string | null) => part && lines.toLowerCase().includes(part.toLowerCase())
  const parts = [lines, has(c.town) ? null : c.town, has(c.postcode) ? null : c.postcode]
  return parts.filter(Boolean).join(', ') || null
}

export function ContactSection({ contacts, firmName }: { contacts: Contact[]; firmName: string | null }) {
  return (
    <Section title="Contact and address">
      {contacts.length === 0 && <p className="muted">No contact details in the seed.</p>}
      {contacts.map((c, i) => (
        <dl key={i} className="facts">
          <Row label="Address">{address(c)}</Row>
          <Row label="Phone">{c.phone && <a href={`tel:${c.phone.replace(/\s+/g, '')}`}>{c.phone}</a>}</Row>
          <Row label="Email">{c.email && <a href={`mailto:${c.email}`}>{c.email}</a>}</Row>
          <Row label="Website">
            {c.website?.trim() ? (
              <NamedLink raw={c.website} label={(u) => firmName ?? domainOf(u)} sub={domainOf} bareDomain />
            ) : (
              <NotAvailable />
            )}
          </Row>
          <Row label="Contact">{c.contact_name}</Row>
        </dl>
      ))}
    </Section>
  )
}

