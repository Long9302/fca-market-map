// Map colours and sizes. The three type colours are the reference dataviz
// palette's first three dark-mode slots, validated all-pairs (CVD and
// normal vision) and for 3:1 contrast against the dark page.

import type { StyleSpecification } from 'maplibre-gl'
import { UK_OUTLINE } from './ukOutline'

export const BASE_STYLE = 'https://basemaps.cartocdn.com/gl/dark-matter-gl-style/style.json'

/** Used when the CARTO style or its tiles can't load: the same near-black
 *  background with a bundled UK and Ireland outline. No glyphs or sprite, so
 *  it needs nothing from the network (our layers are circles only). */
export const FALLBACK_STYLE: StyleSpecification = {
  version: 8,
  name: 'UK outline (offline fallback)',
  sources: { 'uk-outline': { type: 'geojson', data: UK_OUTLINE } },
  layers: [
    { id: 'background', type: 'background', paint: { 'background-color': '#151a1e' } },
    { id: 'uk-land', type: 'fill', source: 'uk-outline', paint: { 'fill-color': '#0e0e0e' } },
    { id: 'uk-coast', type: 'line', source: 'uk-outline', paint: { 'line-color': '#4a5560', 'line-width': 1 } },
  ],
}

/** Give up on CARTO when its style hasn't loaded in this time. */
export const STYLE_TIMEOUT_MS = 10_000
/** ...or when this many base-map tiles fail before any loads. */
export const TILE_FAILURES = 3

/** Centred on the UK. */
export const UK_VIEW = { longitude: -3.2, latitude: 54.6, zoom: 4.6 }
/** West, south, east, north: panning stops a little beyond the UK. */
export const UK_BOUNDS: [number, number, number, number] = [-14, 48.5, 5, 61.5]

export const TYPE_COLOURS: { type: string; colour: string }[] = [
  { type: 'Network', colour: '#338ced' },
  { type: 'Appointed Representative', colour: '#e76624' },
  { type: 'Directly authorised', colour: '#00a888' },
]
export const OTHER_COLOUR = '#9c9c9c'

/** Seed headcount estimate as a number: a count, or the middle of a band
 *  like "11-50"; "1000+" counts as 1000. Null when missing or unreadable. */
export function headcount(v: string | number | null): number | null {
  if (typeof v === 'number') return Number.isFinite(v) && v >= 0 ? v : null
  if (!v) return null
  const nums = v.match(/\d[\d,]*/g)?.map((n) => Number(n.replaceAll(',', '')))
  if (!nums?.length) return null
  return nums.length >= 2 ? (nums[0] + nums[1]) / 2 : nums[0]
}

export const DEFAULT_RADIUS = 5
/** Radius by headcount: grows with log size, 4–16 px; 3 px when unknown. */
export function headcountRadius(n: number | null): number {
  if (n === null) return 3
  return Math.min(16, 4 + 1.6 * Math.log2(1 + n))
}
