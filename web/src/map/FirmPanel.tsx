import { useEffect, useRef } from 'react'
import type { MapFirmProps } from '../api/types'
import { Link } from '../components/Link'
import { shortStatus } from '../obsidian'
import { StatusDot } from '../components/StatusDot'
import { firmPath } from '../router'
import { fmt } from '../text'
import { panelRows } from './panelRows'

interface Props {
  /** Null when nothing is hovered or pinned: the panel shows a hint. */
  title: string | null
  firms: MapFirmProps[]
  pinned: boolean
  onClose: () => void
  /** For clusters: zoom the map into it. */
  onZoom?: () => void
  onPointerEnter: () => void
  onPointerLeave: () => void
  /** History state for a firm link, made when it is clicked. */
  firmState?: () => unknown
}

/** Right-hand panel listing the firms in a cluster (or one hovered firm). */
export function FirmPanel({ title, firms, pinned, onClose, onZoom, onPointerEnter, onPointerLeave, firmState }: Props) {
  if (title === null) {
    return (
      <aside className="firm-panel firm-panel-empty" aria-label="Firms at a point">
        <p className="muted small">
          Hover a numbered cluster to list its firms, or a dot to see that firm. Click a cluster to keep its list
          open.
        </p>
      </aside>
    )
  }
  return <PanelBody {...{ title, firms, pinned, onClose, onZoom, onPointerEnter, onPointerLeave, firmState }} />
}

function PanelBody({ title, firms, pinned, onClose, onZoom, onPointerEnter, onPointerLeave, firmState }: Props & { title: string }) {
  const { rows, more } = panelRows(firms)
  const closeRef = useRef<HTMLButtonElement>(null)
  // When pinned from the keyboard, move focus into the panel.
  useEffect(() => {
    if (pinned) closeRef.current?.focus({ preventScroll: true })
  }, [pinned])

  return (
    <aside
      className="firm-panel"
      aria-label={title}
      onMouseEnter={onPointerEnter}
      onMouseLeave={onPointerLeave}
    >
      <div className="firm-panel-head">
        <h2 className="panel-title">{title}</h2>
        {pinned && (
          <button ref={closeRef} type="button" className="icon-button" onClick={onClose} aria-label="Close list" title="Close (Esc)">
            <span aria-hidden="true">×</span>
          </button>
        )}
      </div>
      {!pinned && onZoom && <p className="muted small firm-panel-hint">Click the cluster to keep this list open.</p>}
      {pinned && <p className="muted small firm-panel-hint">Pinned. Esc or × to close.</p>}
      <ul className="firm-panel-list">
        {rows.map((f) => (
          <li key={f.frn}>
            <Link href={firmPath(f.frn)} state={firmState} className="firm-panel-name">
              {f.name ?? `FRN ${f.frn}`}
            </Link>
            <span className="firm-panel-meta">
              {[f.town, f.type].filter(Boolean).join(' · ') || <span className="muted">—</span>}
            </span>
            {/* Line 3: status, then size, in the normal flow (they wrap, never overlap). */}
            <span className="firm-panel-status">
              <StatusDot label={null} state={f.active_state} />
              {f.size && (
                <>
                  <span className="muted" aria-hidden="true">{' · '}</span>
                  <span className={f.size_value == null ? 'firm-panel-size muted' : 'firm-panel-size'}>{f.size}</span>
                </>
              )}
              {shortStatus(f.obsidian) && (
                <>
                  <span className="muted" aria-hidden="true">{' · '}</span>
                  <span className={`firm-panel-obsidian obsidian-${f.obsidian}`}>{shortStatus(f.obsidian)}</span>
                </>
              )}
            </span>
          </li>
        ))}
      </ul>
      {more > 0 && <p className="muted small firm-panel-more">and {fmt(more)} more</p>}
      {onZoom && (
        <div className="firm-panel-foot">
          <button type="button" className="btn" onClick={onZoom}>
            Zoom in
          </button>
        </div>
      )}
    </aside>
  )
}
