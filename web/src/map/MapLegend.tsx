import type { Feature, Point } from 'geojson'
import type { MapFirmProps } from '../api/types'
import type { MapPalette } from './mapTheme'

/** Colour key with a count per type, and the size note when sizing is on. */
export function MapLegend({ features, sized, palette }: { features: Feature<Point, MapFirmProps>[] | undefined; sized: boolean; palette: MapPalette }) {
  const TYPE_COLOURS = palette.types
  const count = (type: string | null) => features?.filter((f) => f.properties.type === type).length
  const known = new Set(TYPE_COLOURS.map((t) => t.type))
  const other = features?.filter((f) => !known.has(f.properties.type ?? '')).length ?? 0
  return (
    <div className="map-legend" aria-label="Map key">
      <ul>
        {TYPE_COLOURS.map((t) => (
          <li key={t.type}>
            <span className="swatch" style={{ background: t.colour }} aria-hidden="true" />
            <span>{t.type}</span>
            <span className="facet-count">{count(t.type)?.toLocaleString('en-GB') ?? '…'}</span>
          </li>
        ))}
        {other > 0 && (
          <li>
            <span className="swatch" style={{ background: palette.other }} aria-hidden="true" />
            <span>Other</span>
            <span className="facet-count">{other.toLocaleString('en-GB')}</span>
          </li>
        )}
      </ul>
      <p className="muted small">
        {sized
          ? 'Size: seed headcount estimate (third-party, not a client-facing count). Smallest dots: no estimate.'
          : 'Numbered circles are clusters: hover to list their firms, click to keep the list open.'}
      </p>
    </div>
  )
}
