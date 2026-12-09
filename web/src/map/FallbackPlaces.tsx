import { useQuery } from '@tanstack/react-query'
import { useMemo } from 'react'
import { Marker, useMap } from 'react-map-gl/maplibre'
import { PLACES_FILE, parsePlaces, visiblePlaces } from './places'

/** City and town names drawn as HTML (the offline fallback style has no
 *  glyphs for map labels). Recomputed when the view settles. */
export function FallbackPlaces({ zoom, viewKey }: {
  zoom: number
  /** Changes whenever the view does (bounds and zoom). */
  viewKey: string
}) {
  const places = useQuery({
    queryKey: ['places'],
    queryFn: async ({ signal }) => {
      const res = await fetch(PLACES_FILE, { signal })
      if (!res.ok) throw new Error(`HTTP ${res.status}`)
      return parsePlaces(await res.json())
    },
    staleTime: Infinity,
    retry: false,
  })

  const { current: map } = useMap()
  const shown = useMemo(() => {
    if (!map || !places.data) return []
    const canvas = map.getCanvas()
    const width = canvas.clientWidth
    const height = canvas.clientHeight
    return visiblePlaces(places.data, zoom, (p) => map.project([p.longitude, p.latitude]), width, height)
    // viewKey stands in for the map's view (bounds), which isn't React state.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [places.data, zoom, viewKey, map])

  return (
    <>
      {shown.map((p) => (
        <Marker key={p.name + p.longitude} longitude={p.longitude} latitude={p.latitude} anchor="left" style={{ pointerEvents: 'none', zIndex: 1 }}>
          <span className={`place-label place-${p.kind}`}>
            <span className="place-dot" aria-hidden="true" />
            {p.name}
          </span>
        </Marker>
      ))}
    </>
  )
}
