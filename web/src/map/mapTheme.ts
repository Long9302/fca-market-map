// Map colours per theme. Dark: CARTO Dark Matter; light: CARTO Positron.
// Type colours are the reference dataviz palette's first three slots, the
// mode-specific step of each (validated all-pairs for CVD and normal vision
// in both modes). Two light slots (orange, aqua) sit under 3:1 against the
// light map, so in light mode points (and legend swatches) get a dark ring
// that clears 3:1, and the legend names every colour.

import type { Theme } from '../theme/theme'

export interface MapPalette {
  baseStyle: string
  /** Region and district lines. */
  line: string
  /** Our area names (region, district). */
  label: string
  /** Halo behind our and the base map's labels. */
  halo: string
  /** Base map place names (cities, towns, villages)... */
  placeText: string
  /** ...applied to the dim village/suburb layers only, or to every place layer. */
  recolourPlaces: 'dim' | 'all'
  /** Hovered-area tint. */
  hoverFill: string
  hoverOpacity: number
  pointStroke: string
  types: { type: string; colour: string }[]
  other: string
  /** Obsidian status rings: customer green, signing up amber, former grey. */
  rings: { customer: string; signing_up: string; former: string }
  fallback: { background: string; land: string; coast: string }
}

const TYPE_ORDER = ['Network', 'Appointed Representative', 'Directly authorised'] as const

export const MAP_THEMES: Record<Theme, MapPalette> = {
  dark: {
    baseStyle: 'https://basemaps.cartocdn.com/gl/dark-matter-gl-style/style.json',
    line: '#d9dde3',
    label: '#e8eaed',
    halo: '#111217',
    placeText: '#c9ccd1',
    recolourPlaces: 'dim',
    hoverFill: '#ffffff',
    hoverOpacity: 0.09,
    pointStroke: '#0f1113',
    types: TYPE_ORDER.map((type, i) => ({ type, colour: ['#338ced', '#e76624', '#00a888'][i] })),
    other: '#9c9c9c',
    rings: { customer: '#3fd46a', signing_up: '#f5b83d', former: '#b4b8be' },
    fallback: { background: '#151a1e', land: '#0e0e0e', coast: '#4a5560' },
  },
  light: {
    baseStyle: 'https://basemaps.cartocdn.com/gl/positron-gl-style/style.json',
    line: '#4b5563',
    label: '#2a2f36',
    halo: '#ffffff',
    placeText: '#47525d',
    recolourPlaces: 'all',
    hoverFill: '#1d2026',
    hoverOpacity: 0.07,
    pointStroke: '#3a3f47',
    types: TYPE_ORDER.map((type, i) => ({ type, colour: ['#257de0', '#f47230', '#00b894'][i] })),
    other: '#80868e',
    rings: { customer: '#16863a', signing_up: '#b7770e', former: '#6b7078' },
    fallback: { background: '#e4e8ec', land: '#fafaf8', coast: '#8d97a1' },
  },
}
