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

/** One page of results (PAGE_SIZE per page). */
export function useSearch(q: string, filters: Filters, page = 1, enabled = true) {
  const params = toParams(q, filters)
  if (page > 1) params.set('page', String(page))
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
