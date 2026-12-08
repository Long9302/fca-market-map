import type { RefObject } from 'react'
import { Link } from './Link'
import { type ListNav, SearchBox } from './SearchBox'

interface Props {
  q: string
  onSearch: (q: string) => void
  nav: RefObject<ListNav | null>
  homeHref: string
}

export function TopBar({ q, onSearch, nav, homeHref }: Props) {
  return (
    <header className="topbar">
      <Link href={homeHref} className="brand">
        UK adviser market map
      </Link>
      <SearchBox value={q} onSearch={onSearch} nav={nav} />
    </header>
  )
}
