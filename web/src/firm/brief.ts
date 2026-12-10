// The firm page as a call brief: a one-line summary, the text the copy
// buttons put on the clipboard, and the Call / Website links. Facts only:
// anything unknown is left out, never guessed.

import type { Contact, Firm } from '../api/types'
import { serviceLabel, titleCase, visibleServices } from '../text'
import { registerSearchUrl } from './register'
import { websiteTarget } from './urls'

const AR = 'Appointed Representative'
const DA = 'Directly authorised'

/** Services named in the summary, in this order. ADVISORY and OTHER say
 *  nothing; accountancy, legal and software are in the business part. */
const SUMMARY_SERVICES: [code: string, words: string][] = [
  ['INVESTMENT', 'investment'],
  ['RETIREMENT_PLANNING', 'retirement planning'],
  ['MORTGAGES', 'mortgages'],
  ['INSURANCE', 'insurance'],
  ['CORPORATE_ADVISORY', 'corporate advisory'],
]
const NOT_IN_SUMMARY = new Set(['ADVISORY', 'OTHER', 'ACCOUNTANT', 'LEGAL', 'SOFTWARE'])

const clean = (s: string | null | undefined) => (s && s.trim() ? s.trim() : null)

/** "a", "a and b", "a, b and c". */
export function andList(items: string[]): string {
  if (items.length <= 1) return items.join('')
  return `${items.slice(0, -1).join(', ')} and ${items[items.length - 1]}`
}

/** The first contact with this field filled in. */
const first = (firm: Firm, key: keyof Contact) => clean(firm.contacts.find((c) => clean(c[key]))?.[key])

export const firmPhone = (firm: Firm) => first(firm, 'phone')
/** The firm's town for the summary. Some seed towns list several places
 *  ("Edinburgh; Kirkcaldy"): the first is used. */
export const firmTown = (firm: Firm) => {
  const t = clean(first(firm, 'town')?.split(';')[0])
  return t ? titleCase(t) : null
}

/** The website as stored, when it is one (see websiteTarget). */
export function firmWebsiteStored(firm: Firm): string | null {
  const w = first(firm, 'website')
  return w && websiteTarget(w) ? w : null
}

/** The website button's target: the site's homepage (see websiteTarget). */
export function firmWebsite(firm: Firm): string | null {
  const w = firmWebsiteStored(firm)
  return w ? (websiteTarget(w)?.homepage ?? null) : null
}

/** A tel: link: "+44 (0)1454 629 692" → "tel:+441454629692". */
export function telHref(phone: string): string {
  const digits = phone.replace(/^\s*\+44\s*\(0\)/, '+44').replace(/[^\d+]/g, '')
  return `tel:${digits}`
}

/** The address as one line, with the postcode unless the line has it. */
export function firmAddress(firm: Firm): string | null {
  const c = firm.contacts.find((x) => clean(x.address_lines)) ?? firm.contacts.find((x) => clean(x.town))
  const postcode = clean(c?.postcode) ?? clean(firm.postcode)
  const line = clean(c?.address_lines) ?? (c?.town ? titleCase(c.town.trim()) : null)
  if (!line) return postcode
  if (postcode && !line.replace(/\s/g, '').toUpperCase().includes(postcode.replace(/\s/g, '').toUpperCase())) {
    return `${line}, ${postcode}`
  }
  return line
}

/** "Bristol (South Gloucestershire)", the town or district alone, or the
 *  region; null when none is known. */
export function placeText(firm: Firm): string | null {
  const town = firmTown(firm)
  const district = clean(firm.district)
  if (town && district && town.toLowerCase() !== district.toLowerCase()) return `${town} (${district})`
  return town ?? district ?? clean(firm.region)
}

/** The services in words for the summary. */
export function summaryServices(services: string[]): string[] {
  const known = SUMMARY_SERVICES.filter(([code]) => services.includes(code)).map(([, w]) => w)
  const other = services
    .filter((s) => !NOT_IN_SUMMARY.has(s) && !SUMMARY_SERVICES.some(([code]) => code === s))
    .map((s) => serviceLabel(s).toLowerCase())
  return [...known, ...other]
}

/** The network's name for an AR (null if not known). */
const networkName = (firm: Firm) => clean(firm.network?.name) ?? clean(firm.seed_network_name)

/** One sentence from facts, e.g. "Directly authorised, pure advice firm in
 *  Bristol (South Gloucestershire), offering investment, retirement
 *  planning and mortgages." or "Appointed representative of Sense Network,
 *  based in …". Unknown parts are skipped; null when nothing is known. */
export function summary(firm: Firm): string | null {
  const place = placeText(firm)
  const offering = andList(summaryServices(visibleServices(firm.services)))
  const tail = offering ? `, offering ${offering}` : ''
  let head: string
  let placeWord: string
  if (firm.type === AR) {
    const n = networkName(firm)
    head = n ? `Appointed representative of ${n}` : 'Appointed representative'
    placeWord = ', based in'
  } else if (firm.is_network) {
    head = 'Network'
    placeWord = ', based in'
  } else {
    const label = clean(firm.advice_label)
    const kind =
      firm.advice_focus === 'pure'
        ? 'pure advice'
        : firm.advice_focus === 'mixed' && label
          ? label.replace(/^Advice \+ /, 'advice plus ').replace(/^Advice\b/, 'advice')
          : null
    const type = firm.type === DA ? 'Directly authorised' : clean(firm.type)
    if (type && kind) head = `${type}, ${kind} firm`
    else if (type) head = `${type} firm`
    else if (kind) head = `${kind[0].toUpperCase()}${kind.slice(1)} firm`
    else if (place || offering) head = 'Firm'
    else return null
    placeWord = ' in'
  }
  return `${head}${place ? `${placeWord} ${place}` : ''}${tail}.`
}

/** "Copy details": name, phone, website and address, one per line. */
export function detailsText(firm: Firm): string {
  return [clean(firm.name), firmPhone(firm), first(firm, 'website'), firmAddress(firm)].filter(Boolean).join('\n')
}

/** "Copy for CRM": "Label: value" lines, empty fields left out. */
export function crmLines(firm: Firm): string[] {
  const n = firm.network
  const network = n && (n.name || n.frn)
    ? [n.name ?? null, n.frn ? `(FRN ${n.frn}${n.confirmed ? '' : ', unconfirmed'})` : null].filter(Boolean).join(' ')
    : clean(firm.seed_network_name)
  const c = firm.contacts.find((x) => clean(x.address_lines))
  const fields: [string, string | null][] = [
    ['Firm', clean(firm.name)],
    ['FRN', firm.frn],
    ['Type', clean(firm.type)],
    ['Network', network],
    ['Address', clean(c?.address_lines)],
    ['Postcode', clean(firm.postcode) ?? first(firm, 'postcode')],
    ['Region', clean(firm.region)],
    ['District', clean(firm.district)],
    ['Phone', firmPhone(firm)],
    ['Website', first(firm, 'website')],
    ['FCA Register', registerSearchUrl(firm.frn)],
  ]
  return fields.filter(([, v]) => v).map(([label, v]) => `${label}: ${v}`)
}

export const crmText = (firm: Firm) => crmLines(firm).join('\n')

/** A distance as shown in Nearby: "0.4 mi", "7 mi". */
export const milesText = (m: number) => `${Number.isInteger(m) ? m : m.toFixed(1)} mi`
