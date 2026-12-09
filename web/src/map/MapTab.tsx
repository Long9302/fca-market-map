import 'maplibre-gl/dist/maplibre-gl.css'
import type { Feature, FeatureCollection, Point } from 'geojson'
import { useMemo, useRef, useState } from 'react'
import Map, {
  type LayerProps,
  type MapLayerMouseEvent,
  type MapRef,
  Layer,
  Marker,
  NavigationControl,
  Popup,
  Source,
} from 'react-map-gl/maplibre'
import Supercluster, { type ClusterProperties } from 'supercluster'
import { useFilteredTotal, useMapData } from '../api/hooks'
import type { MapFirmProps } from '../api/types'
import type { Filters } from '../filters'
import { firmPath, navigate } from '../router'
import { MapLegend } from './MapLegend'
import { useBaseMap } from './useBaseMap'
import { maplibregl } from './worker'
import {
  DEFAULT_RADIUS,
  OTHER_COLOUR,
  TYPE_COLOURS,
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

interface Hover {
  longitude: number
  latitude: number
  name: string
  town: string | null
}

const colourExpr = [
  'match',
  ['get', 'type'],
  ...TYPE_COLOURS.flatMap((t) => [t.type, t.colour]),
  OTHER_COLOUR,
] as unknown as string

function pointLayer(sized: boolean): LayerProps {
  return {
    id: 'firm-points',
    type: 'circle',
    paint: {
      'circle-color': colourExpr,
      'circle-radius': sized ? (['get', 'radius'] as unknown as number) : DEFAULT_RADIUS,
      'circle-opacity': 0.85,
      'circle-stroke-width': 1,
      'circle-stroke-color': '#0f1113',
    },
  }
}

export default function MapTab({ filters }: { filters: Filters }) {
  const data = useMapData(filters)
  const total = useFilteredTotal(filters)
  const mapRef = useRef<MapRef>(null)
  const [view, setView] = useState<View | null>(null)
  const [sized, setSized] = useState(false)
  const [hover, setHover] = useState<Hover | null>(null)
  const base = useBaseMap()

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

  const onMove = (e: MapLayerMouseEvent) => {
    const f = e.features?.[0]
    if (!f || f.geometry.type !== 'Point') return setHover(null)
    const p = f.properties as MapFirmProps
    const [longitude, latitude] = f.geometry.coordinates
    setHover({ longitude, latitude, name: p.name ?? `FRN ${p.frn}`, town: p.town })
  }
  const onClick = (e: MapLayerMouseEvent) => {
    const frn = (e.features?.[0]?.properties as MapFirmProps | undefined)?.frn
    if (frn) navigate(firmPath(frn))
  }

  const shown = features?.length
  const notShown = total !== undefined && shown !== undefined ? Math.max(0, total - shown) : undefined
  const fmt = (n: number) => n.toLocaleString('en-GB')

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
      <div className={data.isPlaceholderData ? 'map-wrap stale' : 'map-wrap'}>
        <Map
          // Our maplibre instance, with its worker URL set (see worker.ts).
          mapLib={maplibregl}
          ref={mapRef}
          initialViewState={UK_VIEW}
          maxBounds={UK_BOUNDS}
          mapStyle={base.mapStyle}
          interactiveLayerIds={['firm-points']}
          onLoad={() => {
            base.onStyleLoaded()
            updateView()
          }}
          onError={base.onError}
          onData={base.onData}
          onMoveEnd={updateView}
          onMouseMove={onMove}
          onMouseLeave={() => setHover(null)}
          onClick={onClick}
          cursor={hover ? 'pointer' : 'grab'}
          dragRotate={false}
          touchPitch={false}
        >
          <NavigationControl position="top-right" showCompass={false} />
          <Source id="firms" type="geojson" data={points}>
            <Layer {...pointLayer(sized)} />
          </Source>
          {clusters.map((c) => {
            const [longitude, latitude] = c.geometry.coordinates
            const props = c.properties as ClusterProperties
            const size = Math.min(56, 26 + Math.sqrt(props.point_count) * 1.6)
            return (
              <Marker key={`c${props.cluster_id}`} longitude={longitude} latitude={latitude}>
                <button
                  type="button"
                  className="cluster"
                  style={{ width: size, height: size }}
                  aria-label={`${props.point_count} firms here: zoom in`}
                  onClick={(e) => {
                    e.stopPropagation()
                    zoomInto(props.cluster_id, longitude, latitude)
                  }}
                >
                  {props.point_count_abbreviated}
                </button>
              </Marker>
            )
          })}
          {hover && (
            <Popup
              longitude={hover.longitude}
              latitude={hover.latitude}
              closeButton={false}
              closeOnClick={false}
              offset={10}
              className="firm-popup"
            >
              <strong>{hover.name}</strong>
              {hover.town && <div className="muted">{hover.town}</div>}
            </Popup>
          )}
        </Map>
        {base.fallback && (
          <p className="map-fallback" role="status">
            Base map unavailable (CARTO didn't load): showing a simple UK outline.
          </p>
        )}
        <MapLegend features={features} sized={sized} />
      </div>
    </section>
  )
}
