import type { ReactNode, RefObject } from 'react'
import { ThemeSwitch } from '../theme/ThemeSwitch'
import { Link } from './Link'
import { type ListNav, SearchBox } from './SearchBox'

export interface Crumb {
  label: ReactNode
  /** Omit for the current page (the last crumb). */
  href?: string
}

interface Props {
  crumbs: Crumb[]
  q: string
  onSearch: (q: string) => void
  nav: RefObject<ListNav | null>
  /** Quiet outlined buttons on the right. */
  actions?: ReactNode
}

export function TopBar({ crumbs, q, onSearch, nav, actions }: Props) {
  return (
    <div className="topbar">
      <nav className="crumbs" aria-label="Breadcrumb">
        <ol>
          {crumbs.map((c, i) => (
            <li key={i}>
              {i > 0 && (
                <span className="crumb-sep" aria-hidden="true">
                  ›
                </span>
              )}
              {c.href ? (
                <Link href={c.href}>{c.label}</Link>
              ) : (
                <span aria-current="page" className="crumb-current">
                  {c.label}
                </span>
              )}
            </li>
          ))}
        </ol>
      </nav>
      <SearchBox value={q} onSearch={onSearch} nav={nav} />
      <div className="topbar-actions">
        {actions}
        <ThemeSwitch />
      </div>
    </div>
  )
}
