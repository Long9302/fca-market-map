import { describe, expect, it } from 'vitest'
import { firstBaseLabelLayer } from './boundaries'
import { CITY_ZOOM, type Place, parsePlaces, TOWN_ZOOM, visiblePlaces } from './places'

const place = (name: string, kind: Place['kind'], pop: number, longitude: number, latitude = 0): Place => ({ name, kind, pop, longitude, latitude })
// Screen x = 100 px per degree of longitude, y = 100 px per degree of latitude.
const project = (p: Place) => ({ x: p.longitude * 100, y: p.latitude * 100 })
const names = (ps: Place[]) => ps.map((p) => p.name)

const PLACES = [
  place('London', 'city', 8_000_000, 1, 1),
  place('Leeds', 'city', 1_500_000, 5, 1),
  place('Bath', 'town', 90_000, 3, 3),
]

describe('fallback place labels', () => {
  it('cities from zoom ~5, towns from zoom ~8', () => {
    expect(names(visiblePlaces(PLACES, CITY_ZOOM - 0.5, project, 1000, 1000))).toEqual([])
    expect(names(visiblePlaces(PLACES, CITY_ZOOM, project, 1000, 1000))).toEqual(['London', 'Leeds'])
    expect(names(visiblePlaces(PLACES, TOWN_ZOOM, project, 1000, 1000))).toEqual(['London', 'Leeds', 'Bath'])
  })

  it('a larger place wins when labels would overlap', () => {
    const clash = [place('Salford', 'city', 250_000, 1.05, 1), place('Manchester', 'city', 2_000_000, 1, 1)]
    expect(names(visiblePlaces(clash, 6, project, 1000, 1000))).toEqual(['Manchester'])
  })

  it('skips places off screen', () => {
    expect(names(visiblePlaces(PLACES, 9, project, 400, 400))).toEqual(['London', 'Bath'])
  })

  it('parses the GeoJSON file, skipping bad features', () => {
    const parsed = parsePlaces({
      type: 'FeatureCollection',
      features: [
        { type: 'Feature', geometry: { type: 'Point', coordinates: [-0.12, 51.5] }, properties: { name: 'London', kind: 'city', pop: 8 } },
        { type: 'Feature', geometry: { type: 'Point', coordinates: [-2.4, 51.4] }, properties: { name: 'Bath', kind: 'town', pop: 1 } },
        { type: 'Feature', geometry: null, properties: { name: 'Nowhere' } },
        { type: 'Feature', geometry: { type: 'Point', coordinates: [0, 0] }, properties: {} },
      ],
    })
    expect(parsed).toEqual([
      { name: 'London', kind: 'city', pop: 8, longitude: -0.12, latitude: 51.5 },
      { name: 'Bath', kind: 'town', pop: 1, longitude: -2.4, latitude: 51.4 },
    ])
    expect(parsePlaces(null)).toEqual([])
  })
})

describe('layer order', () => {
  it('our layers go below the base map first label layer', () => {
    const layers = [
      { id: 'background', type: 'background' },
      { id: 'roads', type: 'line', source: 'carto' },
      { id: 'region-label', type: 'symbol', source: 'region-labels' },
      { id: 'waterway_label', type: 'symbol', source: 'carto' },
      { id: 'place_city', type: 'symbol', source: 'carto' },
    ]
    expect(firstBaseLabelLayer(layers)).toBe('waterway_label')
  })

  it('none in the offline fallback (no base labels)', () => {
    expect(firstBaseLabelLayer([{ id: 'background', type: 'background' }, { id: 'district-label', type: 'symbol', source: 'district-labels' }])).toBeNull()
  })
})
