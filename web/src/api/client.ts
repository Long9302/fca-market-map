import type {
  AreasResponse,
  BestProspects,
  FilterOptions,
  Firm,
  MapResponse,
  Meta,
  NearbyResponse,
  OverviewResponse,
  Person,
  SearchResponse,
} from './types'

/** An HTTP error from the API, with its status and `{ "error": ... }` text. */
export class ApiError extends Error {
  readonly status: number
  constructor(status: number, message: string) {
    super(message)
    this.status = status
  }
}

async function getJson<T>(path: string, signal?: AbortSignal): Promise<T> {
  const res = await fetch(path, { signal, headers: { Accept: 'application/json' } })
  if (!res.ok) {
    let message = `HTTP ${res.status}`
    try {
      const body = (await res.json()) as { error?: string }
      if (body.error) message = body.error
    } catch {
      // not JSON: keep the status text
    }
    throw new ApiError(res.status, message)
  }
  return (await res.json()) as T
}

/** Records a broken website link (FRN and the stored address). */
async function postReport(frn: string, url: string): Promise<{ reported: boolean; reports: number }> {
  const res = await fetch('/api/link-reports', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
    body: JSON.stringify({ frn, url }),
  })
  if (!res.ok) {
    let message = `HTTP ${res.status}`
    try {
      const body = (await res.json()) as { error?: string }
      if (body.error) message = body.error
    } catch {
      // not JSON
    }
    throw new ApiError(res.status, message)
  }
  return (await res.json()) as { reported: boolean; reports: number }
}

export const api = {
  reportLink: postReport,
  filters: (params: URLSearchParams, signal?: AbortSignal) =>
    getJson<FilterOptions>(`/api/filters?${params}`, signal),
  search: (params: URLSearchParams, signal?: AbortSignal) =>
    getJson<SearchResponse>(`/api/search?${params}`, signal),
  map: (params: URLSearchParams, signal?: AbortSignal) => getJson<MapResponse>(`/api/map?${params}`, signal),
  areas: (params: URLSearchParams, signal?: AbortSignal) => getJson<AreasResponse>(`/api/areas?${params}`, signal),
  prospects: (params: URLSearchParams, signal?: AbortSignal) =>
    getJson<BestProspects>(`/api/prospects?${params}`, signal),
  overview: (params: URLSearchParams, signal?: AbortSignal) =>
    getJson<OverviewResponse>(`/api/overview?${params}`, signal),
  meta: (signal?: AbortSignal) => getJson<Meta>('/api/meta', signal),
  firm: (frn: string, signal?: AbortSignal) =>
    getJson<Firm>(`/api/firms/${encodeURIComponent(frn)}`, signal),
  person: (irn: string, signal?: AbortSignal) =>
    getJson<Person>(`/api/people/${encodeURIComponent(irn)}`, signal),
  nearby: (frn: string, signal?: AbortSignal) =>
    getJson<NearbyResponse>(`/api/firms/${encodeURIComponent(frn)}/nearby`, signal),
}
