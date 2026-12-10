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
  SearchResponse, NotificationsResponse, CheckInsResponse } from './types'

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

export const api = {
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
  checkins: (params: URLSearchParams, signal?: AbortSignal) =>
    getJson<CheckInsResponse>(`/api/checkins?${params}`, signal),
  notifications: (signal?: AbortSignal) => getJson<NotificationsResponse>('/api/notifications', signal),
  firm: (frn: string, signal?: AbortSignal) =>
    getJson<Firm>(`/api/firms/${encodeURIComponent(frn)}`, signal),
  person: (irn: string, signal?: AbortSignal) =>
    getJson<Person>(`/api/people/${encodeURIComponent(irn)}`, signal),
  nearby: (frn: string, signal?: AbortSignal) =>
    getJson<NearbyResponse>(`/api/firms/${encodeURIComponent(frn)}/nearby`, signal),
}
