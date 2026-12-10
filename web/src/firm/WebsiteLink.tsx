import { websiteTarget } from './urls'

/**
 * The one way the app shows a firm's website: a link to the site's homepage
 * (scheme and host only, e.g. https://www.isio.com) opening in a new tab,
 * with the full stored address underneath in small muted text when it had a
 * path. A value that isn't a website is shown as plain text.
 */
export function WebsiteLink({ raw }: { raw: string }) {
  const target = websiteTarget(raw)
  if (!target) return <span className="named-link-plain">{raw}</span>
  return (
    <span className="named-link website-link">
      <a href={target.homepage} target="_blank" rel="noopener noreferrer" title={target.homepage}>
        {target.homepage}{' '}
        <span aria-hidden="true" className="ext-icon">↗</span>
        <span className="visually-hidden">(opens in a new tab)</span>
      </a>
      {target.hasPath && (
        <span className="named-link-sub muted small" title="Address as stored">
          {target.full}
        </span>
      )}
    </span>
  )
}
