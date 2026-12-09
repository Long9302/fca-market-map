// Readability tweaks for the CARTO Dark Matter place labels (cities, towns,
// villages): light text on a dark halo matching our background.

import type { Map as MaplibreMap } from 'maplibre-gl'

const HALO = '#111217'
/** Village, hamlet and suburb names are dim grey in the base style. */
const DIM_PLACES = new Set(['place_villages', 'place_hamlet', 'place_suburbs'])

export function baseLabelReadability(map: MaplibreMap) {
  for (const layer of map.getStyle().layers ?? []) {
    if (layer.type !== 'symbol' || !layer.id.startsWith('place_')) continue
    map.setPaintProperty(layer.id, 'text-halo-color', HALO)
    map.setPaintProperty(layer.id, 'text-halo-width', 1.6)
    if (DIM_PLACES.has(layer.id)) map.setPaintProperty(layer.id, 'text-color', '#c9ccd1')
  }
}
