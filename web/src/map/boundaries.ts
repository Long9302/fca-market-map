// ONS region (ITL1) and local authority district boundaries, drawn between
// the base map and the firm points. Files come from
// scripts/fetch_boundaries.sh (web/public/boundaries/); if they are missing
// the map simply has no outlines.

import type { SymbolLayerSpecification } from 'maplibre-gl'
import type { MapPalette } from './mapTheme'
import type { LayerProps } from 'react-map-gl/maplibre'

export const ONS_ATTRIBUTION =
  'Contains National Statistics data © Crown copyright and database right; ' +
  'Contains OS data © Crown copyright and database right'

export const BOUNDARY_FILES = {
  regions: '/boundaries/regions.geojson',
  regionLabels: '/boundaries/regions-labels.geojson',
  districts: '/boundaries/districts.geojson',
  districtLabels: '/boundaries/districts-labels.geojson',
}

/** Regions below this zoom, districts above; outlines fade over FADE either side. */
export const AREA_ZOOM = 6.5
const FADE = 0.5
const LO = AREA_ZOOM - FADE
const HI = AREA_ZOOM + FADE

/** District names fade out again here, where the base map's towns and
 *  villages take over. */
const DISTRICT_LABEL_MAX = 11

/** CARTO's font stack (Dark Matter and Positron), so labels use glyphs it serves. */
const FONT = ['Montserrat Medium', 'Open Sans Regular', 'Noto Sans Regular', 'Noto Sans CJK JP Regular']

const hovered = ['boolean', ['feature-state', 'hover'], false]
const fadeOut = (max: number) => ['interpolate', ['linear'], ['zoom'], LO, max, HI, 0]
const fadeIn = (max: number) => ['interpolate', ['linear'], ['zoom'], LO, 0, HI, max]

// Fills are near-transparent: they carry the hover highlight and make the
// whole area hoverable. Only one level is hoverable at a time.
const regionFill = (p: MapPalette): LayerProps => ({
  id: 'region-fill',
  type: 'fill',
  source: 'regions',
  maxzoom: AREA_ZOOM,
  paint: { 'fill-color': p.hoverFill, 'fill-opacity': ['case', hovered, p.hoverOpacity, 0.002] as unknown as number },
})
const districtFill = (p: MapPalette): LayerProps => ({
  id: 'district-fill',
  type: 'fill',
  source: 'districts',
  minzoom: AREA_ZOOM,
  paint: { 'fill-color': p.hoverFill, 'fill-opacity': ['case', hovered, p.hoverOpacity, 0.002] as unknown as number },
})
const regionLine = (p: MapPalette): LayerProps => ({
  id: 'region-line',
  type: 'line',
  source: 'regions',
  maxzoom: HI,
  layout: { 'line-join': 'round' },
  paint: {
    'line-color': p.line,
    'line-width': ['case', hovered, 2.4, 1.2] as unknown as number,
    'line-opacity': fadeOut(0.8) as unknown as number,
  },
})
const districtLine = (p: MapPalette): LayerProps => ({
  id: 'district-line',
  type: 'line',
  source: 'districts',
  minzoom: LO,
  layout: { 'line-join': 'round' },
  paint: {
    'line-color': p.line,
    'line-width': ['case', hovered, 2.2, 0.8] as unknown as number,
    'line-opacity': fadeIn(0.6) as unknown as number,
  },
})
const regionLabel = (p: MapPalette): LayerProps => ({
  id: 'region-label',
  type: 'symbol',
  source: 'region-labels',
  maxzoom: HI,
  layout: { 'text-field': ['get', 'name'], 'text-font': FONT, 'text-size': 12.5, 'text-max-width': 8 } as SymbolLayerSpecification['layout'],
  paint: { 'text-color': p.label, 'text-halo-color': p.halo, 'text-halo-width': 1.5, 'text-opacity': fadeOut(0.95) as unknown as number },
})
const districtLabel = (p: MapPalette): LayerProps => ({
  id: 'district-label',
  type: 'symbol',
  source: 'district-labels',
  minzoom: LO,
  maxzoom: DISTRICT_LABEL_MAX,
  layout: {
    'text-field': ['get', 'name'],
    'text-font': FONT,
    'text-size': 11.5,
    'text-max-width': 8,
    'text-padding': 4,
  } as SymbolLayerSpecification['layout'],
  paint: {
    'text-color': p.label,
    'text-halo-color': p.halo,
    'text-halo-width': 1.5,
    'text-opacity': ['interpolate', ['linear'], ['zoom'], LO, 0, HI, 0.9, DISTRICT_LABEL_MAX - 1, 0.9, DISTRICT_LABEL_MAX, 0] as unknown as number,
  },
})

/** All our boundary layers in the palette's colours (memoise per theme). */
export function boundaryLayers(p: MapPalette) {
  return {
    regionFill: regionFill(p),
    regionLine: regionLine(p),
    districtFill: districtFill(p),
    districtLine: districtLine(p),
    regionLabel: regionLabel(p),
    districtLabel: districtLabel(p),
  }
}

export const AREA_FILL_LAYERS = ['region-fill', 'district-fill']

/** Our sources: their errors say nothing about whether the base map works. */
export const OWN_SOURCE_IDS = ['firms', 'uk-outline', 'regions', 'districts', 'region-labels', 'district-labels', 'places']

/** Our layers sit below the base map's first label layer, so its place
 *  names draw above our lines and fills, and (as MapLibre places labels from
 *  the top of the stack down) win when they collide with our area names.
 *  Null when the style has no labels (the offline fallback). */
export function firstBaseLabelLayer(layers: { id: string; type: string; source?: string }[]): string | null {
  const own = new Set(OWN_SOURCE_IDS)
  return layers.find((l) => l.type === 'symbol' && !(l.source && own.has(l.source)))?.id ?? null
}
