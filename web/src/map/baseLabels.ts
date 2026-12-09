// Readability tweaks for the CARTO base map's place labels (cities, towns,
// villages): text on a solid halo matching our background, per theme.

import type { Map as MaplibreMap } from 'maplibre-gl'
import type { MapPalette } from './mapTheme'

/** Dim in both base styles (Dark Matter grey; Positron #697b89 on a
 *  half-transparent halo, under 4.5:1). */
const DIM_PLACES = new Set(['place_villages', 'place_hamlet', 'place_suburbs'])

export function baseLabelReadability(map: MaplibreMap, p: MapPalette) {
  for (const layer of map.getStyle().layers ?? []) {
    if (layer.type !== 'symbol' || !layer.id.startsWith('place_')) continue
    map.setPaintProperty(layer.id, 'text-halo-color', p.halo)
    map.setPaintProperty(layer.id, 'text-halo-width', 1.6)
    if (p.recolourPlaces === 'all' || DIM_PLACES.has(layer.id)) map.setPaintProperty(layer.id, 'text-color', p.placeText)
  }
}
