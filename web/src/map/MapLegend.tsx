import type { Feature, Point } from 'geojson'
import type { MapFirmProps } from '../api/types'
import type { MapPalette } from './mapTheme'
import { useMeta } from '../api/hooks'
import { ObsidianSource, obsidianKnown } from '../obsidian'

const RINGS = [
  ['customer', 'Obsidian customer'],
  ['signing_up', 'Signing up'],
  ['former', 'Former customer'],
] as const

/** Colour key with a count per type, and the Obsidian rings (with their
 *  source) once the customer list is loaded. */
export function MapLegend({ features, palette }: { features: Feature<Point, MapFirmProps>[] | undefined; palette: MapPalette }) {
  const obsidian = useMeta().data?.obsidian
  const ringCount = (v: string) => features?.filter((f) => f.properties.obsidian === v).length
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
      {obsidianKnown(obsidian) && (
        <>
          <ul className="map-legend-rings" aria-label="Obsidian status rings">
            {RINGS.map(([v, label]) => (
              <li key={v}>
                <span className="ring-swatch" style={{ borderColor: palette.rings[v] }} aria-hidden="true" />
                <span>{label}</span>
                <span className="facet-count">{ringCount(v)?.toLocaleString('en-GB') ?? '…'}</span>
              </li>
            ))}
          </ul>
          <p className="muted small">
            <ObsidianSource obsidian={obsidian} prefix="Rings: " />
          </p>
        </>
      )}
      <p className="muted small">
        Numbered circles are clusters: hover to list their firms, click to keep the list open.
      </p>
    </div>
  )
}
