// Fallback place labels (Natural Earth UK cities and towns), shown only when
// the CARTO base map, which has its own place labels, fails to load.

export const PLACES_FILE = '/places/places.geojson'
export const PLACES_ATTRIBUTION = 'Places: Made with Natural Earth (public domain)'
/** Cities from this zoom, towns from TOWN_ZOOM. */
export const CITY_ZOOM = 5
export const TOWN_ZOOM = 8

export interface Place {
  name: string
  kind: 'city' | 'town'
  pop: number
  longitude: number
  latitude: number
}

interface Box {
  x0: number
  y0: number
  x1: number
  y1: number
}

/** Approximate label box at screen point (x, y): a dot then the name to its right. */
function labelBox(p: Place, x: number, y: number): Box {
  const charW = p.kind === 'city' ? 7.4 : 6.6
  return { x0: x - 4, y0: y - 9, x1: x + 10 + p.name.length * charW, y1: y + 9 }
}
const overlaps = (a: Box, b: Box) => a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1

/**
 * The places to label at this zoom: cities from CITY_ZOOM, towns from
 * TOWN_ZOOM, larger places first, skipping any whose label would overlap one
 * already placed (or fall outside width × height). `project` gives screen
 * pixels for a place.
 */
export function visiblePlaces(
  places: Place[],
  zoom: number,
  project: (p: Place) => { x: number; y: number },
  width: number,
  height: number,
): Place[] {
  const shown: Place[] = []
  const boxes: Box[] = []
  const ordered = [...places].sort((a, b) => b.pop - a.pop || a.name.localeCompare(b.name))
  for (const p of ordered) {
    if (zoom < (p.kind === 'city' ? CITY_ZOOM : TOWN_ZOOM)) continue
    const { x, y } = project(p)
    if (x < 0 || y < 0 || x > width || y > height) continue
    const box = labelBox(p, x, y)
    if (boxes.some((b) => overlaps(b, box))) continue
    boxes.push(box)
    shown.push(p)
  }
  return shown
}

/** Places from the GeoJSON file; features without a name or point are skipped. */
export function parsePlaces(geojson: unknown): Place[] {
  const features = (geojson as { features?: unknown[] })?.features
  if (!Array.isArray(features)) return []
  return features.flatMap((f) => {
    const feature = f as { geometry?: { type?: string; coordinates?: number[] }; properties?: Record<string, unknown> }
    const c = feature.geometry?.type === 'Point' ? feature.geometry.coordinates : undefined
    const p = feature.properties ?? {}
    if (!c || typeof p.name !== 'string' || !p.name) return []
    return [{
      name: p.name,
      kind: p.kind === 'city' ? 'city' : 'town',
      pop: typeof p.pop === 'number' ? p.pop : 0,
      longitude: c[0],
      latitude: c[1],
    } satisfies Place]
  })
}
