import { TAB_PATHS, type Tab } from '../router'
import { Link } from './Link'

const TABS: { tab: Tab; label: string }[] = [
  { tab: 'list', label: 'List' },
  { tab: 'map', label: 'Map' },
  { tab: 'overview', label: 'Overview' },
]

/** Tab links keep the query string, so filters carry across tabs. */
export function Tabs({ current, search }: { current: Tab; search: string }) {
  return (
    <nav className="tabs" role="tablist">
      {TABS.map((t) => (
        <Link
          key={t.tab}
          href={TAB_PATHS[t.tab] + search}
          role="tab"
          aria-selected={t.tab === current}
          className={t.tab === current ? 'tab tab-current' : 'tab'}
        >
          {t.label}
        </Link>
      ))}
    </nav>
  )
}
