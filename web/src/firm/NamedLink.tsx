import { linkTarget } from './urls'

/**
 * Link text `label` opening `raw` in a new tab, with `sub` in small muted text under it.
 * Only http(s) URLs link (plus bare domains when `bareDomain` is set);
 * anything else is shown as plain text.
 */
export function NamedLink({ raw, label, sub, bareDomain = false }: {
  raw: string
  label: (u: URL) => string
  sub: (u: URL) => string
  bareDomain?: boolean
}) {
  const target = linkTarget(raw, { bareDomain })
  if (!target) return <span className="named-link-plain">{raw}</span>
  const { href, url: u } = target
  return (
    <span className="named-link">
      <a href={href} target="_blank" rel="noopener noreferrer" title={href}>
        {label(u)}{' '}
        <span aria-hidden="true" className="ext-icon">↗</span>
        <span className="visually-hidden">(opens in a new tab)</span>
      </a>
      <span className="named-link-sub muted small">{sub(u)}</span>
    </span>
  )
}
