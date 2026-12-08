import type { Contact } from '../api/types'
import { Row, Section } from './Section'

/** Only http(s) links become clickable. */
function webHref(site: string): string | null {
  const url = /^https?:\/\//i.test(site) ? site : `https://${site}`
  try {
    const u = new URL(url)
    return u.protocol === 'http:' || u.protocol === 'https:' ? u.href : null
  } catch {
    return null
  }
}

/** Address lines, adding town and postcode only when the lines lack them. */
function address(c: Contact): string | null {
  const lines = c.address_lines ?? ''
  const has = (part: string | null) => part && lines.toLowerCase().includes(part.toLowerCase())
  const parts = [lines, has(c.town) ? null : c.town, has(c.postcode) ? null : c.postcode]
  return parts.filter(Boolean).join(', ') || null
}

export function ContactSection({ contacts }: { contacts: Contact[] }) {
  return (
    <Section title="Contact and address">
      {contacts.length === 0 && <p className="muted">No contact details in the seed.</p>}
      {contacts.map((c, i) => (
        <dl key={i} className="facts">
          <Row label="Address">{address(c)}</Row>
          <Row label="Phone">{c.phone && <a href={`tel:${c.phone.replace(/\s+/g, '')}`}>{c.phone}</a>}</Row>
          <Row label="Email">{c.email && <a href={`mailto:${c.email}`}>{c.email}</a>}</Row>
          <Row label="Website">{c.website && <WebLink site={c.website} />}</Row>
          <Row label="Contact">{c.contact_name}</Row>
        </dl>
      ))}
    </Section>
  )
}

function WebLink({ site }: { site: string }) {
  const href = webHref(site)
  return href ? (
    <a href={href} target="_blank" rel="noopener noreferrer nofollow" className="external">
      {site}
    </a>
  ) : (
    <>{site}</>
  )
}
