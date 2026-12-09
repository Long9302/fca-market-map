import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { forwardRef, useEffect, useImperativeHandle, useState } from 'react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { fromSearch } from '../filters'
import { FirmPage } from '../pages/FirmPage'
import { matchRoute, navigate, useLocation } from '../router'
import MapTab, { URL_DELAY_MS } from './MapTab'
import { formatAt, parseAt, savedView, stripMapView, viewFromSearch, withMapView } from './mapPosition'
import { UK_VIEW } from './style'

// jsdom has no WebGL: a stand-in map that records how it opened, keeps a
// centre and zoom, and lets the test pan and click like a user.
type Position = { latitude: number; longitude: number; zoom: number }
interface Fake {
  opened: Position[]
  center: { lat: number; lng: number }
  zoom: number
  props: Record<string, (e?: unknown) => void>
  open: (v: Position) => void
  setProps: (p: Record<string, unknown>) => void
  /** Pan and zoom, then fire moveend as maplibre does. */
  moveTo: (lat: number, lng: number, zoom: number) => void
}
const fake = vi.hoisted(() => {
  const f = { opened: [], center: { lat: 0, lng: 0 }, zoom: 0, props: {} } as unknown as Fake
  f.open = (v) => {
    f.opened.push(v)
    f.center = { lat: v.latitude, lng: v.longitude }
    f.zoom = v.zoom
  }
  f.setProps = (p) => {
    f.props = p as Fake['props']
  }
  return f
})

vi.mock('./worker', () => ({ maplibregl: {} }))
vi.mock('./baseLabels', () => ({ baseLabelReadability: () => {} }))
vi.mock('react-map-gl/maplibre', () => {
  const Map = forwardRef(function FakeMap(props: Record<string, unknown>, ref) {
    // Opens once at its initial view, then loads (as maplibre does).
    const [load] = useState(() => {
      fake.open(props.initialViewState as Position)
      return props.onLoad as () => void
    })
    useEffect(() => fake.setProps(props))
    useEffect(() => load(), [load])
    useImperativeHandle(ref, () => ({
      getMap: () => ({ on: () => {}, getStyle: () => ({ layers: [] }), getSource: () => undefined, setFeatureState: () => {} }),
      getCenter: () => fake.center,
      getZoom: () => fake.zoom,
      getBounds: () => ({
        getWest: () => fake.center.lng - 1,
        getSouth: () => fake.center.lat - 1,
        getEast: () => fake.center.lng + 1,
        getNorth: () => fake.center.lat + 1,
      }),
      easeTo: () => {},
    }))
    return <div data-testid="map" />
  })
  const Nothing = () => null
  return { default: Map, Layer: Nothing, Marker: Nothing, NavigationControl: Nothing, Source: Nothing }
})

fake.moveTo = (lat, lng, zoom) => {
  fake.center = { lat, lng }
  fake.zoom = zoom
  act(() => fake.props.onMoveEnd())
}
const clickFirm = (frn: string) =>
  act(() => fake.props.onClick({ features: [{ layer: { id: 'firm-points' }, properties: { frn } }] }))

const FIRM = {
  type: 'Feature',
  geometry: { type: 'Point', coordinates: [-2.24, 53.48] },
  properties: { frn: '123456', name: 'Oak Wealth Ltd', town: 'Manchester', type: 'Directly authorised', is_active: true, active_state: 'active', network_frn: null, region: 'North West', district_code: 'E08000003' },
}

/** The map page and the firm page, routed as the app does. */
function Pages() {
  const { pathname, search } = useLocation()
  const route = matchRoute(pathname)
  return route.page === 'firm' ? <FirmPage frn={route.frn} /> : <MapTab filters={fromSearch(search).filters} />
}

function draw(url: string) {
  window.history.replaceState(null, '', url)
  vi.stubGlobal('scrollTo', () => {}) // jsdom doesn't scroll
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const u = String(input)
      if (u.startsWith('/api/map')) return Response.json({ type: 'FeatureCollection', features: [FIRM] })
      if (u.startsWith('/api/filters')) return Response.json({ counts: { total: 1 } })
      if (u.startsWith('/api/areas')) return Response.json({ regions: [], districts: [] })
      return new Promise<Response>(() => {}) // the firm itself: still loading
    }),
  )
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <QueryClientProvider client={client}>
      <Pages />
    </QueryClientProvider>,
  )
}

const here = () => window.location.pathname + window.location.search
const lastOpened = () => fake.opened[fake.opened.length - 1]
const MANCHESTER = { latitude: 53.48, longitude: -2.24, zoom: 11.5 }

beforeEach(() => {
  fake.opened = []
  window.sessionStorage.clear()
})
afterEach(() => vi.unstubAllGlobals())

describe('map position in the URL', () => {
  it('parses and writes "lat,lng,zoom", rejecting junk and places off the map', () => {
    expect(parseAt('53.48,-2.24,11.5')).toEqual(MANCHESTER)
    for (const bad of [null, '', '53.48,-2.24', '53.48,,11.5', 'a,b,c', '40.7,-74,10', '53.48,-2.24,99']) {
      expect(parseAt(bad)).toBeNull()
    }
    expect(formatAt({ latitude: 53.480123, longitude: -2.2400999, zoom: 11.5 })).toBe('53.4801,-2.2401,11.5')
    // An old link's size=headcount is dropped (no headcount sizing any more).
    const s = withMapView('?region=London&size=headcount', { position: MANCHESTER })
    expect(s).toBe('?region=London&at=53.48%2C-2.24%2C11.5')
    expect(viewFromSearch(s)).toEqual({ position: MANCHESTER })
    expect(stripMapView(s)).toBe('?region=London')
    expect(stripMapView('?at=1,2,3')).toBe('')
  })

  it('fits the UK when there is no saved position', async () => {
    draw('/map')
    await screen.findByTestId('map')
    expect(lastOpened()).toEqual(UK_VIEW)
  })

  it('pan, open a firm, Back: same centre, zoom and filters, panel closed', async () => {
    draw('/map?region=North%20West')
    await screen.findByTestId('map')
    fake.moveTo(53.48, -2.24, 11.5)
    // Debounced: written once panning stops, replacing (not adding) the entry.
    const entries = window.history.length
    await waitFor(() => expect(here()).toBe('/map?region=North+West&at=53.48%2C-2.24%2C11.5'), { timeout: URL_DELAY_MS * 5 })
    expect(window.history.length).toBe(entries)

    // Pan again and open a firm before the delay is up: still kept.
    fake.moveTo(53.4, -2.3, 12)
    clickFirm('123456')
    expect(window.location.pathname).toBe('/firm/123456')
    const back = screen.getByRole('link', { name: '← Back to results' })
    expect(back).toHaveAttribute('href', '/map?region=North+West&at=53.4%2C-2.3%2C12')

    act(() => window.history.back())
    await waitFor(() => expect(window.location.pathname).toBe('/map'))
    await screen.findByTestId('map')
    expect(here()).toBe('/map?region=North+West&at=53.4%2C-2.3%2C12')
    expect(lastOpened()).toEqual({ latitude: 53.4, longitude: -2.3, zoom: 12 })
    expect(fake.center).toEqual({ lat: 53.4, lng: -2.3 })
    expect(fake.zoom).toBe(12)
    // No stale hover: the panel shows its hint, not a firm.
    expect(screen.getByRole('complementary', { name: 'Firms at a point' })).toHaveClass('firm-panel-empty')
  })

  it('"Back to results" returns to the same position; no headcount toggle', async () => {
    draw('/map?at=53.48,-2.24,11.5&size=headcount')
    await screen.findByTestId('map')
    expect(lastOpened()).toEqual(MANCHESTER)
    expect(screen.queryByRole('switch')).toBeNull()
    expect(screen.queryByText(/headcount/i)).toBeNull()
    clickFirm('123456')
    fireEvent.click(screen.getByRole('link', { name: '← Back to results' }))
    await screen.findByTestId('map')
    expect(lastOpened()).toEqual(MANCHESTER)
    expect(fake.zoom).toBe(11.5)
  })

  it('the sidebar Map link (filters only) reopens at the last position this session', async () => {
    draw('/map')
    await screen.findByTestId('map')
    fake.moveTo(51.5, -0.12, 10)
    act(() => navigate('/firm/123456'))
    expect(savedView()?.position).toEqual({ latitude: 51.5, longitude: -0.12, zoom: 10 })
    act(() => navigate('/map?region=London'))
    await screen.findByTestId('map')
    expect(lastOpened()).toEqual({ latitude: 51.5, longitude: -0.12, zoom: 10 })
    await waitFor(() => expect(here()).toBe('/map?region=London&at=51.5%2C-0.12%2C10'), { timeout: URL_DELAY_MS * 5 })
  })

  it('a filter change keeps the position in the URL', async () => {
    draw('/map?at=53.48,-2.24,11.5')
    await screen.findByTestId('map')
    act(() => navigate('/map?region=Wales'))
    await waitFor(() => expect(here()).toBe('/map?region=Wales&at=53.48%2C-2.24%2C11.5'), { timeout: URL_DELAY_MS * 5 })
  })

  it('without sessionStorage, the URL still works', async () => {
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('blocked')
    })
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('blocked')
    })
    draw('/map?at=53.48,-2.24,11.5')
    await screen.findByTestId('map')
    expect(lastOpened()).toEqual(MANCHESTER)
    expect(savedView()).toBeNull()
    vi.restoreAllMocks()
  })
})
