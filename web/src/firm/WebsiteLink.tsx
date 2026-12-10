import { websiteTarget } from './urls'

/**
 * The one way the app shows a firm's website: the firm's name ("Isio Group ↗")
 * linking to the site's homepage in a new tab. No web address is shown on
 * the page: the full stored address is the hover tooltip, and screen readers
 * hear "Isio Group website, opens in a new tab" with the address as its
 * description. A value that isn't a website is shown as plain text.
 */
export function WebsiteLink({ raw, name, className }: { raw: string; name: string | null; className?: string }) {
  const target = websiteTarget(raw)
  if (!target) return <span className="named-link-plain">{raw}</span>
  const label = name?.trim() || 'Firm'
  return (
    <a
      className={className ? `website-link ${className}` : 'website-link'}
      href={target.homepage}
      target="_blank"
      rel="noopener noreferrer"
      title={target.full}
      aria-label={`${label} website, opens in a new tab`}
    >
      {name?.trim() || 'Website'} <span aria-hidden="true" className="ext-icon">↗</span>
    </a>
  )
}
