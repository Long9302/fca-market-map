import { PanelLeftClose, PanelLeftOpen } from 'lucide-react'
import type { ReactNode } from 'react'
import { NOTIFICATIONS_PATH, TAB_PATHS, type Tab } from '../router'
import { Link } from './Link'

const ITEMS: { tab: Tab; label: string; icon: ReactNode }[] = [
  { tab: 'list', label: 'Search', icon: <SearchIcon /> },
  { tab: 'map', label: 'Map', icon: <MapIcon /> },
  { tab: 'overview', label: 'Overview', icon: <BarsIcon /> },
]

interface Props {
  /** The current view, or null off the list views (firm page, 404). */
  current: Tab | 'notifications' | null
  /** Unread notifications (of types not muted), for the badge. */
  unread?: number
  /** Query string carried across views, so filters stay applied. */
  search: string
  collapsed: boolean
  onToggle: () => void
}

/** Left navigation: app title, then Search, Map and Overview. Collapses to icons. */
export function Sidebar({ current, search, collapsed, onToggle, unread = 0 }: Props) {
  const onNotifications = current === 'notifications'
  const badge = unread > 99 ? '99+' : String(unread)
  const notificationsLabel = unread > 0 ? `Notifications, ${unread} unread` : 'Notifications'

  return (
    <aside className={collapsed ? 'sidebar sidebar-collapsed' : 'sidebar'} aria-label="App">
      <div className="sidebar-head">
        {!collapsed && (
          <Link href={TAB_PATHS.list + search} className="sidebar-title">
            UK adviser market map
          </Link>
        )}
        <button
          type="button"
          className="icon-button sidebar-toggle"
          onClick={onToggle}
          aria-expanded={!collapsed}
          aria-controls="sidebar-nav"
          aria-label={collapsed ? 'Expand sidebar' : 'Collapse sidebar'}
          title={collapsed ? 'Expand sidebar' : 'Collapse sidebar'}
        >
          {collapsed ? (
            <PanelLeftOpen size={18} strokeWidth={1.75} aria-hidden="true" />
          ) : (
            <PanelLeftClose size={18} strokeWidth={1.75} aria-hidden="true" />
          )}
        </button>
      </div>
      <nav id="sidebar-nav" aria-label="Views">
        <ul className="sidebar-nav">
          {ITEMS.map((it) => {
            const here = it.tab === current
            return (
              <li key={it.tab}>
                <Link
                  href={TAB_PATHS[it.tab] + search}
                  className={here ? 'nav-item nav-item-current' : 'nav-item'}
                  aria-current={here ? 'page' : undefined}
                  title={collapsed ? it.label : undefined}
                >
                  <span className="nav-icon" aria-hidden="true">
                    {it.icon}
                  </span>
                  <span className={collapsed ? 'visually-hidden' : 'nav-label'}>{it.label}</span>
                </Link>
              </li>
            )
          })}
          <li>
            <Link
              href={NOTIFICATIONS_PATH}
              className={onNotifications ? 'nav-item nav-item-current' : 'nav-item'}
              aria-current={onNotifications ? 'page' : undefined}
              aria-label={notificationsLabel}
              title={collapsed ? notificationsLabel : undefined}
            >
              <span className="nav-icon" aria-hidden="true">
                <BellIcon />
                {collapsed && unread > 0 && <span className="nav-dot" />}
              </span>
              <span className={collapsed ? 'visually-hidden' : 'nav-label'}>Notifications</span>
              {!collapsed && unread > 0 && (
                <span className="nav-badge" aria-hidden="true">
                  {badge}
                </span>
              )}
            </Link>
          </li>
        </ul>
      </nav>
    </aside>
  )
}

const svg = { width: 16, height: 16, viewBox: '0 0 16 16', fill: 'none', stroke: 'currentColor', strokeWidth: 1.5 }

function SearchIcon() {
  return (
    <svg {...svg}>
      <circle cx="7" cy="7" r="4.5" />
      <path d="M10.5 10.5 14 14" strokeLinecap="round" />
    </svg>
  )
}

function MapIcon() {
  return (
    <svg {...svg}>
      <path d="M2 4l4-1.5 4 1.5 4-1.5v9.5L10 13.5 6 12l-4 1.5z" strokeLinejoin="round" />
      <path d="M6 2.5V12M10 4v9.5" />
    </svg>
  )
}

function BellIcon() {
  return (
    <svg {...svg}>
      <path d="M4 11.5V7a4 4 0 0 1 8 0v4.5l1 1.5H3z" strokeLinejoin="round" />
      <path d="M6.5 14.5a1.6 1.6 0 0 0 3 0" strokeLinecap="round" />
    </svg>
  )
}

function BarsIcon() {
  return (
    <svg {...svg}>
      <path d="M2.5 13.5h11M4.5 11V7M8 11V3.5M11.5 11V8.5" strokeLinecap="round" />
    </svg>
  )
}
