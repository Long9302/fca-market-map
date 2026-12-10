import type { ProspectKind, ProspectType } from './types'
import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { ApiError, api } from './client'
import { type Filters, toParams } from '../filters'

/** Filter options with live counts for the current query and filters. */
export function useFilterOptions(q: string, filters: Filters) {
  const params = toParams(q, filters)
  return useQuery({
    queryKey: ['filters', params.toString()],
    queryFn: ({ signal }) => api.filters(params, signal),
    placeholderData: keepPreviousData,
  })
}

/** One page of results (PAGE_SIZE per page), optionally sorted ("name",
 *  "-town", ...; default: ranked, or active first then name). */
export function useSearch(q: string, filters: Filters, page = 1, enabled = true, sort: string | null = null) {
  const params = toParams(q, filters)
  if (page > 1) params.set('page', String(page))
  if (sort) params.set('sort', sort)
  return useQuery({
    enabled,
    queryKey: ['search', params.toString()],
    queryFn: ({ signal }) => api.search(params, signal),
    placeholderData: keepPreviousData,
  })
}

export function useFirm(frn: string) {
  return useQuery({
    queryKey: ['firm', frn],
    queryFn: ({ signal }) => api.firm(frn, signal),
    // A 404 won't change on retry.
    retry: (count, err) => !(err instanceof ApiError && err.status === 404) && count < 2,
  })
}

export function usePerson(irn: string) {
  return useQuery({
    queryKey: ['person', irn],
    queryFn: ({ signal }) => api.person(irn, signal),
    retry: (count, err) => !(err instanceof ApiError && err.status === 404) && count < 2,
  })
}

/** Placed firms for the map (filters only; search text doesn't apply). */
export function useMapData(filters: Filters) {
  const params = toParams('', filters)
  return useQuery({
    queryKey: ['map', params.toString()],
    queryFn: ({ signal }) => api.map(params, signal),
    placeholderData: keepPreviousData,
  })
}

/** Placed firms by region and district, for the map's area hover (filters only). */
export function useAreas(filters: Filters) {
  const params = toParams('', filters)
  return useQuery({
    queryKey: ['areas', params.toString()],
    queryFn: ({ signal }) => api.areas(params, signal),
    placeholderData: keepPreviousData,
  })
}

/** Totals for the overview (filters only). */
export function useOverview(filters: Filters, enabled = true) {
  const params = toParams('', filters)
  return useQuery({
    enabled,
    queryKey: ['overview', params.toString()],
    queryFn: ({ signal }) => api.overview(params, signal),
    placeholderData: keepPreviousData,
  })
}

/** One page (20) of one of the overview's prospect lists for the filters:
 *  best prospects (kind "true"), "winback" or "expand". */
export function useProspects(filters: Filters, page: number, kind: ProspectKind = 'true', only: ProspectType | null = null) {
  const params = toParams('', filters)
  if (kind !== 'true') params.set('kind', kind)
  if (only) params.set('prospect_type', only)
  if (page > 1) params.set('page', String(page))
  return useQuery({
    queryKey: ['prospects', params.toString()],
    queryFn: ({ signal }) => api.prospects(params, signal),
    placeholderData: keepPreviousData,
  })
}

/** Firms passing the filters (no search text): what export and the map use. */
export function useFilteredTotal(filters: Filters): number | undefined {
  return useFilterOptions('', filters).data?.counts.total
}

/** What the database holds: is it the demo, are advisers counted. */
/** Customers due for an anniversary check-in (with the list filters). */
export function useCheckins(filters: Filters, enabled = true) {
  const params = toParams('', filters)
  return useQuery({
    enabled,
    queryKey: ['checkins', params.toString()],
    queryFn: ({ signal }) => api.checkins(params, signal),
    placeholderData: keepPreviousData,
  })
}

export function useNotifications() {
  return useQuery({
    queryKey: ['notifications'],
    queryFn: ({ signal }) => api.notifications(signal),
    staleTime: 60_000,
  })
}

export function useMeta() {
  return useQuery({ queryKey: ['meta'], queryFn: ({ signal }) => api.meta(signal), staleTime: 60_000 })
}

/** Firms within 10 miles (and an AR's network members nearby). */
export function useNearby(frn: string, enabled = true) {
  return useQuery({ enabled, queryKey: ['nearby', frn], queryFn: ({ signal }) => api.nearby(frn, signal) })
}
