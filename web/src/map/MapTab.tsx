import 'maplibre-gl/dist/maplibre-gl.css'
import type { Feature, FeatureCollection, Point } from 'geojson'
import { useEffect, useMemo, useRef, useState } from 'react'
import Map, {
  type LayerProps,
  type MapLayerMouseEvent,
  type MapRef,
  Layer,
  Marker,
  NavigationControl,
  Source,
} from 'react-map-gl/maplibre'
import Supercluster, { type ClusterProperties } from 'supercluster'
import { useAreas, useFilteredTotal, useMapData } from '../api/hooks'
import type { MapFirmProps } from '../api/types'
import type { Filters } from '../filters'
import { firmPath, navigate } from '../router'
import {
  AREA_FILL_LAYERS,
  firstBaseLabelLayer,
  BOUNDARY_FILES,
  ONS_ATTRIBUTION,
  boundaryLayers,
} from './boundaries'
import { baseLabelReadability } from './baseLabels'
import { FallbackPlaces } from './FallbackPlaces'
import { FirmPanel } from './FirmPanel'
import { MapLegend } from './MapLegend'
import { MAP_THEMES, type MapPalette } from './mapTheme'
import { type Theme, useTheme } from '../theme/theme'
import { useHoverPanel } from './useHoverPanel'
import { PLACES_ATTRIBUTION, PLACES_FILE } from './places'
import { useBaseMap } from './useBaseMap'
import { maplibregl } from './worker'
import { fmt } from '../text'
import {
  DEFAULT_RADIUS,
  UK_BOUNDS,
  UK_VIEW,
  headcount,
  headcountRadius,
} from './style'

/** Point properties for the layer: the API's plus a precomputed radius. */
type PointProps = MapFirmProps & { radius: number }

interface View {
  bbox: [number, number, number, number]
  zoom: number
}

/** What the side panel shows: a cluster's firms, or one firm. */
type PanelContent =
  | { kind: 'cluster'; id: number; count: number; longitude: number; latitude: number }
  | { kind: 'firm'; firm: MapFirmProps }

/** The area under the pointer (region or district), keyed by its code. */
interface AreaHover {
  source: 'regions' | 'districts'
  code: string
  name: string
}

const colourExpr = (p: MapPalette) =>
  ['match', ['get', 'type'], ...p.types.flatMap((t) => [t.type, t.colour]), p.other] as unknown as string

function pointLayer(sized: boolean, p: MapPalette): LayerProps {
  return {
    id: 'firm-points',
    type: 'circle',
    paint: {
      'circle-color': colourExpr(p),
      'circle-radius': sized ? (['get', 'radius'] as unknown as number) : DEFAULT_RADIUS,
      'circle-opacity': 0.85,
      'circle-stroke-width': 1,
      'circle-stroke-color': p.pointStroke,
    },
  }
}

export default function MapTab({ filters }: { filters: Filters }) {
  const data = useMapData(filters)
  const total = useFilteredTotal(filters)
  const mapRef = useRef<MapRef>(null)
  const [view, setView] = useState<View | null>(null)
  const [sized, setSized] = useState(false)
  const [overPoint, setOverPoint] = useState(false)
  const [area, setArea] = useState<AreaHover | null>(null)
  const areas = useAreas(filters)
  const panel = useHoverPanel<PanelContent>()
  const { theme } = useTheme()
  const palette = MAP_THEMES[theme]
  const layers = useMemo(() => boundaryLayers(palette), [palette])
  const base = useBaseMap(theme)
  // The base map's first label layer: our boundary layers go below it, so its
  // place names draw on top. Firm points stay above everything. Recorded per
  // theme: after a theme switch our layers sit under the firm points until
  // the new base style has loaded and its label layer is known.
  const [baseLabels, setBaseLabels] = useState<{ theme: Theme; id: string } | null>(null)
  const below = !base.fallback && baseLabels?.theme === theme ? baseLabels.id : 'firm-points'
  const themeRef = useRef(theme)
  useEffect(() => {
    themeRef.current = theme
  }, [theme])

  const features = data.data?.features
  const index = useMemo(() => {
    const sc = new Supercluster<PointProps>({ radius: 50, maxZoom: 11 })
    sc.load(
      (features ?? []).map((f) => {
        const n = headcount(f.properties.employee_count_estimate)
        return { ...f, properties: { ...f.properties, radius: headcountRadius(n) } }
      }),
    )
    return sc
  }, [features])

  const { clusters, points } = useMemo(() => {
    if (!view) return { clusters: [], points: { type: 'FeatureCollection', features: [] } as FeatureCollection<Point, PointProps> }
    const all = index.getClusters(view.bbox, Math.floor(view.zoom))
    const clusters = all.filter((f) => 'cluster' in f.properties && f.properties.cluster)
    const singles = all.filter((f) => !('cluster' in f.properties && f.properties.cluster)) as Feature<Point, PointProps>[]
    return { clusters, points: { type: 'FeatureCollection', features: singles } as FeatureCollection<Point, PointProps> }
  }, [index, view])

  const updateView = () => {
    const map = mapRef.current
    if (!map) return
    const b = map.getBounds()
    setView({ bbox: [b.getWest(), b.getSouth(), b.getEast(), b.getNorth()], zoom: map.getZoom() })
  }

  const zoomInto = (clusterId: number, longitude: number, latitude: number) => {
    const zoom = Math.min(index.getClusterExpansionZoom(clusterId), 16)
    mapRef.current?.easeTo({ center: [longitude, latitude], zoom, duration: 500 })
  }

  // Highlight the hovered area through feature state (sources use promoteId: code).
  const areaRef = useRef<AreaHover | null>(null)
  const setAreaHover = (next: AreaHover | null) => {
    const prev = areaRef.current
    if (prev?.code === next?.code && prev?.source === next?.source) return
    const map = mapRef.current?.getMap()
    if (map) {
      if (prev && map.getSource(prev.source)) map.setFeatureState({ source: prev.source, id: prev.code }, { hover: false })
      if (next && map.getSource(next.source)) map.setFeatureState({ source: next.source, id: next.code }, { hover: true })
    }
    areaRef.current = next
    setArea(next)
  }

  const onMove = (e: MapLayerMouseEvent) => {
    // Pointer over a cluster marker: the marker's own handlers deal with it.
    if ((e.originalEvent.target as Element | null)?.closest?.('.maplibregl-marker')) {
      setAreaHover(null)
      setOverPoint(false)
      return
    }
    const fs = e.features ?? []
    const point = fs.find((f) => f.layer.id === 'firm-points')
    const a = fs.find((f) => AREA_FILL_LAYERS.includes(f.layer.id))
    setAreaHover(
      a
        ? {
            source: a.layer.id === 'region-fill' ? 'regions' : 'districts',
            code: String(a.properties.code),
            name: String(a.properties.name),
          }
        : null,
    )
    setOverPoint(!!point)
    if (point) {
      const firm = point.properties as MapFirmProps
      panel.hover({ kind: 'firm', firm }, `firm:${firm.frn}`)
    }
    else panel.leave()
  }
  const onLeave = () => {
    setAreaHover(null)
    setOverPoint(false)
    panel.leave()
  }
  const onClick = (e: MapLayerMouseEvent) => {
    const point = e.features?.find((f) => f.layer.id === 'firm-points')
    const frn = (point?.properties as MapFirmProps | undefined)?.frn
    if (frn) navigate(firmPath(frn))
  }

  // New data (filters changed): cluster ids no longer mean the same firms.
  const { close: closePanel } = panel
  useEffect(() => closePanel(), [index, closePanel])

  // Firm count for the hovered area under the current filters.
  const areaCount = useMemo(() => {
    if (!area || !areas.data) return undefined
    const list = area.source === 'regions' ? areas.data.regions.map((r) => [r.name, r.count] as const) : areas.data.districts.map((d) => [d.code, d.count] as const)
    const key = area.source === 'regions' ? area.name : area.code
    return list.find(([k]) => k === key)?.[1] ?? 0
  }, [area, areas.data])

  // The panel's firms: a cluster's leaves (all of them; the panel shows 20).
  const panelView = useMemo(() => {
    const c = panel.content
    if (!c) return null
    if (c.kind === 'firm') return { title: '1 firm here', firms: [c.firm], cluster: null }
    let firms: MapFirmProps[]
    try {
      firms = index.getLeaves(c.id, Infinity).map((f) => f.properties)
    } catch {
      return null // cluster no longer exists (data or view changed)
    }
    return { title: `${fmt(c.count)} firms here`, firms, cluster: c }
  }, [panel.content, index])

  const zoomTarget = panelView?.cluster ?? null
  const shown = features?.length
  const notShown = total !== undefined && shown !== undefined ? Math.max(0, total - shown) : undefined

  return (
    <section className="panel map-tab" aria-label="Map of firms">
      <div className="map-bar">
        <span className="count">
          {shown === undefined ? 'Loading firms…' : <><strong>{fmt(shown)}</strong> firms on the map</>}
          {notShown !== undefined && notShown > 0 && (
            <span className="muted"> · {fmt(notShown)} firms not shown on map (no location)</span>
          )}
        </span>
        <label className="map-size-toggle">
          <input type="checkbox" role="switch" checked={sized} onChange={(e) => setSized(e.target.checked)} />
          <span>Size by headcount estimate (seed, not client-facing)</span>
        </label>
      </div>
      {data.isError && <p className="state error">Map data failed: {data.error.message}</p>}
      <div className="map-body">
        <div className={data.isPlaceholderData ? 'map-wrap stale' : 'map-wrap'}>
          <Map
            // Our maplibre instance, with its worker URL set (see worker.ts).
            mapLib={maplibregl}
            ref={mapRef}
            initialViewState={UK_VIEW}
            maxBounds={UK_BOUNDS}
            mapStyle={base.mapStyle}
            interactiveLayerIds={['firm-points', ...AREA_FILL_LAYERS]}
            onLoad={() => {
              base.onStyleLoaded()
              const map = mapRef.current?.getMap()
              if (map) {
                // Each base style (first load, theme switch, fallback):
                // restyle its place labels and find where our layers go.
                // Our sources and layers re-add themselves (react-map-gl).
                const onStyle = () => {
                  const t = themeRef.current
                  baseLabelReadability(map, MAP_THEMES[t])
                  const id = firstBaseLabelLayer(map.getStyle().layers ?? [])
                  setBaseLabels(id ? { theme: t, id } : null)
                }
                map.on('style.load', onStyle)
                onStyle()
              }
              updateView()
            }}
            onError={base.onError}
            onData={base.onData}
            onMoveEnd={updateView}
            onMouseMove={onMove}
            onMouseLeave={onLeave}
            onClick={onClick}
            cursor={overPoint ? 'pointer' : 'grab'}
            dragRotate={false}
            touchPitch={false}
          >
            <NavigationControl position="top-right" showCompass={false} />
            <Source id="firms" type="geojson" data={points}>
              <Layer {...pointLayer(sized, palette)} />
            </Source>
            {/* Boundaries and area names: above the base map's land and roads,
                below its place labels (which also win label collisions), and
                below the firm points. */}
            <Source id="regions" type="geojson" data={BOUNDARY_FILES.regions} promoteId="code" attribution={ONS_ATTRIBUTION}>
              <Layer {...layers.regionFill} beforeId={below} />
              <Layer {...layers.regionLine} beforeId={below} />
            </Source>
            <Source id="districts" type="geojson" data={BOUNDARY_FILES.districts} promoteId="code" attribution={ONS_ATTRIBUTION}>
              <Layer {...layers.districtFill} beforeId={below} />
              <Layer {...layers.districtLine} beforeId={below} />
            </Source>
            {/* Labels need the base map's glyphs: none in the offline fallback. */}
            {!base.fallback && (
              <>
                <Source id="region-labels" type="geojson" data={BOUNDARY_FILES.regionLabels}>
                  <Layer {...layers.regionLabel} beforeId={below} />
                </Source>
                <Source id="district-labels" type="geojson" data={BOUNDARY_FILES.districtLabels}>
                  <Layer {...layers.districtLabel} beforeId={below} />
                </Source>
              </>
            )}
            {/* Offline fallback: our own city and town names (Natural Earth). */}
            {base.fallback && (
              <Source id="places" type="geojson" data={PLACES_FILE} attribution={PLACES_ATTRIBUTION}>
                {/* Invisible: puts the source's credit in the attribution. */}
                <Layer id="places-credit" type="circle" paint={{ 'circle-opacity': 0, 'circle-radius': 0 }} beforeId="firm-points" />
              </Source>
            )}
            {base.fallback && view && (
              <FallbackPlaces zoom={view.zoom} viewKey={view.bbox.join(',') + view.zoom} />
            )}
            {clusters.map((c) => {
              const [longitude, latitude] = c.geometry.coordinates
              const props = c.properties as ClusterProperties
              const size = Math.min(56, 26 + Math.sqrt(props.point_count) * 1.6)
              const content: PanelContent = { kind: 'cluster', id: props.cluster_id, count: props.point_count, longitude, latitude }
              return (
                <Marker key={`c${props.cluster_id}`} longitude={longitude} latitude={latitude} style={{ zIndex: 2 }}>
                  <button
                    type="button"
                    className={panel.content?.kind === 'cluster' && panel.content.id === props.cluster_id ? 'cluster cluster-active' : 'cluster'}
                    style={{ width: size, height: size }}
                    aria-label={`${props.point_count} firms here: list them`}
                    aria-expanded={panel.pinned && panel.content?.kind === 'cluster' && panel.content.id === props.cluster_id}
                    onMouseEnter={() => panel.hover(content, `cluster:${props.cluster_id}`)}
                    onMouseLeave={panel.leave}
                    onFocus={() => panel.hover(content, `cluster:${props.cluster_id}`)}
                    onBlur={panel.leave}
                    onClick={(e) => {
                      e.stopPropagation()
                      panel.pin(content, `cluster:${props.cluster_id}`)
                    }}
                  >
                    {props.point_count_abbreviated}
                  </button>
                </Marker>
              )
            })}
          </Map>
          <div className="map-notes">
            {base.fallback && (
              <p className="map-fallback" role="status">
                Base map unavailable (CARTO didn't load): showing a simple UK outline.
              </p>
            )}
            {area && (
              <p className="map-area" aria-live="polite">
                <strong>{area.name}</strong>{' '}
                <span className="muted">
                  · {areaCount === undefined ? '…' : `${fmt(areaCount)} ${areaCount === 1 ? 'firm' : 'firms'} on the map`}
                </span>
              </p>
            )}
          </div>
          <MapLegend features={features} sized={sized} palette={palette} />
        </div>
        <FirmPanel
          title={panelView?.title ?? null}
          firms={panelView?.firms ?? []}
          pinned={panel.pinned}
          onClose={panel.close}
          onPointerEnter={panel.hold}
          onPointerLeave={panel.leave}
          onZoom={zoomTarget ? () => {
            panel.close()
            zoomInto(zoomTarget.id, zoomTarget.longitude, zoomTarget.latitude)
          } : undefined}
        />
      </div>
    </section>
  )
}
