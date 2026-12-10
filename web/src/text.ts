// Display text shared across the app.

/** Services kept in the data (and CSV exports) but never shown in the app:
 *  the seed's catch-all "Other" says nothing useful. The server leaves
 *  them out of the Service filter too (serve::filters::HIDDEN_SERVICES). */
export const HIDDEN_SERVICES: ReadonlySet<string> = new Set(['OTHER'])

/** The services to show, in the given order. */
export function visibleServices(codes: readonly string[]): string[] {
  return codes.filter((c) => !HIDDEN_SERVICES.has(c))
}

/** A firm's Services line: "Advisory · Investment"; "Not specified" when
 *  it lists only hidden ones (Other); "" when it lists none. */
export function servicesText(codes: readonly string[]): string {
  const shown = visibleServices(codes)
  if (shown.length) return shown.map(serviceLabel).join(' · ')
  return codes.length ? 'Not specified' : ''
}

/** "RETIREMENT_PLANNING" → "Retirement planning". */
export function serviceLabel(code: string): string {
  const words = code.replaceAll('_', ' ').trim().toLowerCase()
  return words.charAt(0).toUpperCase() + words.slice(1)
}

/** Whole number in en-GB style: 4,138. */
export const fmt = (n: number) => n.toLocaleString('en-GB')

// Words kept lower case inside place names ("Newcastle upon Tyne",
// "Stoke-on-Trent"), except as the first word.
const SMALL_WORDS = new Set(['upon', 'on', 'under', 'in', 'by', 'the', 'of', 'and', 'le', 'la', 'de', 'en', 'sub', 'next', 'super'])

/** A town in title case, for display only: "pewsey wharf swindon" →
 *  "Pewsey Wharf Swindon", "STOKE-ON-TRENT" → "Stoke-on-Trent". Names that
 *  already mix cases ("McLean") are left as they are. */
export function titleCase(text: string): string {
  if (/[a-z]/.test(text) && /[A-Z]/.test(text)) return text
  let first = true
  return text.toLowerCase().replace(/[a-zà-ÿ]+(?:'[a-z]+)?/g, (word, offset: number) => {
    const startOfName = first
    first = false
    if (!startOfName && SMALL_WORDS.has(word) && offset > 0) return word
    return word[0].toUpperCase() + word.slice(1)
  })
}

const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December']

/** "2019-04-17" → "17 April 2019"; anything else as given. */
export function longDate(iso: string): string {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso.trim())
  if (!m) return iso
  const month = MONTHS[Number(m[2]) - 1]
  return month ? `${Number(m[3])} ${month} ${m[1]}` : iso
}
