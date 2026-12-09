import { httpUrl } from './urls'

/** Links on the firm page that leave the app: http(s) only, named, with the address underneath. */

/**
 * Link text `label` opening `raw` in a new tab, with `sub` in small muted text under it.
 * Anything that isn't an http(s) URL is shown as plain text.
 */
export function NamedLink({ raw, label, sub }: {
  raw: string
  label: (u: URL) => string
  sub: (u: URL) => string
}) {
  const u = httpUrl(raw)
  if (!u) return <span className="named-link-plain">{raw}</span>
  return (
    <span className="named-link">
      <a href={raw.trim()} target="_blank" rel="noopener noreferrer" title={raw.trim()}>
        {label(u)}{' '}
        <span aria-hidden="true" className="ext-icon">↗</span>
        <span className="visually-hidden">(opens in a new tab)</span>
      </a>
      <span className="named-link-sub muted small">{sub(u)}</span>
    </span>
  )
}
