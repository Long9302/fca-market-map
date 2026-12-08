// Forgiving text matching for the network search: case, punctuation and
// apostrophes are ignored, so "st james" finds "St. James's Place".

export function normalise(s: string): string {
  return s
    .toLowerCase()
    .normalize('NFKD')
    .replace(/[̀-ͯ]/g, '')
    .replace(/['’.]/g, '')
    .replace(/&/g, ' and ')
    .replace(/[^a-z0-9]+/g, ' ')
    .trim()
}

/** Every word of the query appears in the name (or the query does, spaces
 *  ignored), or the query is part of the FRN. */
export function matches(query: string, name: string, frn: string): boolean {
  const q = normalise(query)
  if (!q) return true
  const digits = query.replace(/\D/g, '')
  if (digits && digits === query.trim() && frn.includes(digits)) return true
  const n = normalise(name)
  // Word by word, or ignoring spaces ("stjames").
  return q.split(' ').every((word) => n.includes(word)) || n.replaceAll(' ', '').includes(q.replaceAll(' ', ''))
}
