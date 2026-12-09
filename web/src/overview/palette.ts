import type { Series } from './Legend'

// Chart colours (CSS vars in index.css, stepped per theme and checked with
// the dataviz palette validator): the three firm types, and an ordinal blue
// ramp for size bands with grey for "Unknown".

export const DA = 'Directly authorised'
export const AR = 'Appointed Representative'
export const NETWORK = 'Network'

export const TYPE_SERIES: Series[] = [
  { key: DA, label: 'Directly authorised', color: 'var(--series-da)' },
  { key: AR, label: 'Appointed representative', color: 'var(--series-ar)' },
  { key: NETWORK, label: 'Network', color: 'var(--series-network)' },
]

/** Colour for a band label from /api/overview `size.bands`. */
export function bandColor(band: string): string {
  const i = ['1', '2–5', '6–10', '11–50', '50+'].indexOf(band)
  if (i >= 0) return `var(--band-${i + 1})`
  return band === '0' ? 'var(--band-0)' : 'var(--band-unknown)'
}

/** A band's label for people: "1 person", "2–5", "More than 50", ... */
export function bandLabel(band: string, unit: string): string {
  if (band === 'Unknown') return 'Not known'
  if (band === '50+') return `More than 50 ${unit}`
  if (band === '1') return `1 ${unit.replace(/s$/, '')}`
  return `${band} ${unit}`
}

export const pct = (share: number) => `${Math.round(share * 100)}%`
