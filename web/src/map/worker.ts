// maplibre-gl fetches and parses the style and tiles in a web worker, which
// by default it looks for next to its own file (maplibre-gl-worker.mjs).
// Vite moves maplibre (into node_modules/.vite/deps in dev, into a bundle in
// production) without the worker, so the worker fails to load and nothing
// but our HTML cluster markers ever draws: a black map. Ship the worker as an
// asset and tell maplibre where it is.
//
// react-map-gl would otherwise import its own copy of maplibre, which never
// sees setWorkerUrl, so the map must be given this module (`mapLib`).
import * as maplibregl from 'maplibre-gl'
import workerUrl from 'maplibre-gl/dist/maplibre-gl-worker.mjs?url'

maplibregl.setWorkerUrl(workerUrl)

export { maplibregl }
