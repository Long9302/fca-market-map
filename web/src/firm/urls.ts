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

/**
 * A bare domain, e.g. "www.example.co.uk" or "example.co.uk": dot-separated
 * labels ending in a letters-only top-level domain, an optional trailing
 * slash, nothing else (no scheme, path, query, port or spaces). A leading
 * "www." doesn't count as a label, so "www.example" is not a domain.
 */
const DOMAIN = /^(?:[a-z0-9](?:[a-z0-9-]*[a-z0-9])?\.)+[a-z]{2,}$/i

function isBareDomain(text: string): boolean {
  return DOMAIN.test(text.replace(/\/$/, '').replace(/^www\./i, ''))
}

export interface LinkTarget {
  /** What the link points at. */
  href: string
  url: URL
}

/**
 * Where a stored value may link to: an http(s) URL as stored, or, with
 * `bareDomain`, a bare domain (with or without "www.") as "https://" + the value. Anything else
 * (javascript:, ftp:, other text) is null and is shown as plain text.
 */
export function linkTarget(raw: string, { bareDomain = false } = {}): LinkTarget | null {
  const text = raw.trim()
  const href = httpUrl(text) ? text : bareDomain && isBareDomain(text) ? `https://${text}` : null
  const url = href === null ? null : httpUrl(href)
  return href !== null && url ? { href, url } : null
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

export interface WebsiteTarget {
  /** The site's homepage, scheme and host only, e.g. "https://www.isio.com":
   *  both the link's text and its target. */
  homepage: string
  /** The stored value, trimmed. */
  full: string
  /** True when the stored address goes beyond the homepage (a path, query
   *  or fragment): shown underneath so nothing is lost. */
  hasPath: boolean
}

/**
 * A stored website as a link to its homepage. Accepts an http(s) URL or a
 * domain without a scheme, with or without a path ("www.isio.com",
 * "isio.com/contact"); a missing scheme becomes https://. Anything else
 * (javascript:, ftp:, free text) is null and shown as plain text. Same rule
 * as `homepage` in src/serve/links.rs.
 */
export function websiteTarget(raw: string): WebsiteTarget | null {
  const full = raw.trim()
  let url = httpUrl(full)
  if (!url && !/^[a-z][a-z0-9+.-]*:/i.test(full)) {
    // A trailing dot ("example.co.uk.") is still the same domain.
    const host = full.split(/[/?#]/, 1)[0].replace(/\.$/, '')
    if (isBareDomain(host)) {
      try {
        url = new URL(`https://${host}${full.slice(host.length + (full.charAt(host.length) === '.' ? 1 : 0))}`)
      } catch {
        url = null
      }
    }
  }
  if (!url || !url.hostname.includes('.')) return null
  const hasPath = url.pathname.replace(/\/+$/, '') !== '' || url.search !== '' || url.hash !== ''
  return { homepage: `${url.protocol}//${url.host.replace(/\.(?=$|:)/, '')}`, full, hasPath }
}
