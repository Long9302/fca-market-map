// Map styles and sizes. Colours per theme live in mapTheme.ts.

import type { StyleSpecification } from 'maplibre-gl'
import type { Theme } from '../theme/theme'
import { MAP_THEMES } from './mapTheme'
import { UK_OUTLINE } from './ukOutline'

/** Used when the CARTO style or its tiles can't load: a plain background
 *  with a bundled UK and Ireland outline, in the theme's colours. No glyphs
 *  or sprite, so it needs nothing from the network. */
function fallbackStyle(theme: Theme): StyleSpecification {
  const c = MAP_THEMES[theme].fallback
  return {
    version: 8,
    name: `UK outline (offline fallback, ${theme})`,
    sources: { 'uk-outline': { type: 'geojson', data: UK_OUTLINE } },
    layers: [
      { id: 'background', type: 'background', paint: { 'background-color': c.background } },
      { id: 'uk-land', type: 'fill', source: 'uk-outline', paint: { 'fill-color': c.land } },
      { id: 'uk-coast', type: 'line', source: 'uk-outline', paint: { 'line-color': c.coast, 'line-width': 1 } },
    ],
  }
}
export const FALLBACK_STYLES: Record<Theme, StyleSpecification> = { dark: fallbackStyle('dark'), light: fallbackStyle('light') }

/** Give up on CARTO when its style hasn't loaded in this time. */
export const STYLE_TIMEOUT_MS = 10_000
/** ...or when this many base-map tiles fail before any loads. */
export const TILE_FAILURES = 3

/** Centred on the UK. */
export const UK_VIEW = { longitude: -3.2, latitude: 54.6, zoom: 4.6 }
/** West, south, east, north: panning stops a little beyond the UK. */
export const UK_BOUNDS: [number, number, number, number] = [-14, 48.5, 5, 61.5]


export const DEFAULT_RADIUS = 5
