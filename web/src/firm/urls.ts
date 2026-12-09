/** URL helpers for links that leave the app. */

/** The parsed URL when `raw` is an absolute http:// or https:// URL, else null. */
export function httpUrl(raw: string): URL | null {
  const text = raw.trim()
  if (!/^https?:\/\//i.test(text)) return null
  try {
    const u = new URL(text)
    return u.protocol === 'http:' || u.protocol === 'https:' ? u : null
  } catch {
    return null
  }
}

/** Host without a leading "www.", e.g. "abvision.co.uk". */
export function domainOf(u: URL): string {
  return u.hostname.replace(/^www\./i, '')
}

/** Host and path without "www." or a trailing slash, e.g. "linkedin.com/company/abvision-inc". */
export function shortUrl(u: URL): string {
  const path = u.pathname.replace(/\/+$/, '')
  return domainOf(u) + safeDecode(path)
}

function safeDecode(s: string): string {
  try {
    return decodeURIComponent(s)
  } catch {
    return s
  }
}
