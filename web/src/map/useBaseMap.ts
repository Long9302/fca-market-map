import { useCallback, useEffect, useRef, useState } from 'react'
import type { ErrorEvent, MapSourceDataEvent, MapStyleDataEvent } from 'react-map-gl/maplibre'
import { OWN_SOURCE_IDS } from './boundaries'
import type { Theme } from '../theme/theme'
import { MAP_THEMES } from './mapTheme'
import { FALLBACK_STYLES, STYLE_TIMEOUT_MS, TILE_FAILURES } from './style'

/** Our own sources, whose errors say nothing about the base map. */
const OWN_SOURCES = new Set(OWN_SOURCE_IDS)

/** The CARTO base map for the theme, falling back to the bundled UK outline when its style
 *  fails or times out, or when its tiles keep failing before any loads. */
export function useBaseMap(theme: Theme) {
  const [fallback, setFallback] = useState(false)
  const styleLoaded = useRef(false)
  const tileLoaded = useRef(false)
  const tileFailures = useRef(0)

  useEffect(() => {
    const t = setTimeout(() => {
      if (!styleLoaded.current) setFallback(true)
    }, STYLE_TIMEOUT_MS)
    return () => clearTimeout(t)
  }, [])

  /** Call from the map's onLoad (the style has loaded). */
  const onStyleLoaded = useCallback(() => {
    styleLoaded.current = true
  }, [])

  const onError = useCallback((e: ErrorEvent) => {
    const sourceId = (e as ErrorEvent & { sourceId?: string }).sourceId
    if (!styleLoaded.current) {
      console.warn('Base map style failed; using the UK outline.', e.error)
      setFallback(true)
    } else if (sourceId && !OWN_SOURCES.has(sourceId) && !tileLoaded.current) {
      tileFailures.current += 1
      if (tileFailures.current >= TILE_FAILURES) {
        console.warn('Base map tiles failing; using the UK outline.', e.error)
        setFallback(true)
      }
    }
  }, [])

  const onData = useCallback((e: MapSourceDataEvent | MapStyleDataEvent) => {
    if (e.dataType === 'source' && e.tile && !OWN_SOURCES.has(e.sourceId)) tileLoaded.current = true
  }, [])

  return { mapStyle: fallback ? FALLBACK_STYLES[theme] : MAP_THEMES[theme].baseStyle, fallback, onStyleLoaded, onError, onData }
}
