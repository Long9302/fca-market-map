// The feedback email for a customer's anniversary check-in, from the
// editable template web/src/templates/feedback-email.txt:
//
//   Subject: <one line>
//   Body:
//   <the rest>
//
// {firm_name}, {signed_up} and {active_advisers} are filled in; anything in
// [square brackets] is left for the sender to fill in. The draft opens in
// the user's email app (mailto:) with "To" empty, or is copied: nothing is
// ever sent from here.
import template from '../templates/feedback-email.txt?raw'
import { longDate } from '../text'

export interface EmailTemplate {
  subject: string
  body: string
}

export interface EmailVars {
  firm_name: string
  /** ISO date. */
  signed_up: string
  active_advisers: number
}

/** "Subject: ..." then "Body:" and the body. A template without them is
 *  all body, with a plain subject. */
export function parseTemplate(raw: string): EmailTemplate {
  const text = raw.replace(/\r\n?/g, '\n')
  const m = /^Subject:[ \t]*(.*)\n(?:Body:[ \t]*\n)?([\s\S]*)$/.exec(text)
  if (!m) return { subject: 'Your year with Obsidian', body: text.trim() }
  return { subject: m[1].trim(), body: m[2].replace(/\s+$/, '') }
}

/** The template with the firm's details in. Unknown {placeholders} stay. */
export function fill(t: EmailTemplate, v: EmailVars): EmailTemplate {
  const values: Record<string, string> = {
    firm_name: v.firm_name,
    signed_up: longDate(v.signed_up),
    active_advisers: String(v.active_advisers),
  }
  const put = (s: string) => s.replace(/\{(\w+)\}/g, (all, key: string) => values[key] ?? all)
  return { subject: put(t.subject), body: put(t.body) }
}

export function feedbackEmail(v: EmailVars, raw: string = template): EmailTemplate {
  return fill(parseTemplate(raw), v)
}

/** A mailto: link with no recipient: subject and body percent-encoded,
 *  line breaks as CRLF (RFC 6068). */
export function mailtoHref(e: EmailTemplate): string {
  const enc = (s: string) => encodeURIComponent(s.replace(/\r?\n/g, '\r\n'))
  return `mailto:?subject=${enc(e.subject)}&body=${enc(e.body)}`
}

/** Subject and body as one text, for the clipboard. */
export function emailText(e: EmailTemplate): string {
  return `Subject: ${e.subject}\n\n${e.body}\n`
}
