import type { FeatureCollection, Point } from 'geojson'

// Types for the JSON returned by `fca-map serve` (src/serve/api.rs).

/** "closed" = no longer authorised; "unknown" still counts as active. */
export type ActiveState = 'active' | 'closed' | 'unknown'

export interface SearchResult {
  frn: string
  name: string | null
  town: string | null
  postcode: string | null
  type: string | null
  status: string | null
  is_active: boolean | null
  active: boolean
  active_state: ActiveState
  /** Why it matched; null when browsing by filters only. */
  match: 'frn' | 'name' | 'postcode' | 'town' | 'word' | 'text' | null
  /** The linked network (as on the firm page); null when none is linked. */
  network_name: string | null
  network_frn: string | null
  /** How the network link was made: 'seed_frn' (seed gives the FRN) or
   *  'seed_name_inferred' (matched by name, unconfirmed); null if none. */
  network_link_source: string | null
  region: string | null
  district: string | null
  phone: string | null
}

export interface SearchResponse {
  query: string | null
  /** Every match, across all pages. */
  total: number
  /** 1-based. */
  page: number
  page_size: number
  /** 0 when there are no matches. */
  page_count: number
  results: SearchResult[]
}

export interface NetworkOption {
  frn: string
  name: string | null
  members: number
}

/** Live counts: option -> firms, each facet counted with every current
 *  filter except its own, so a count equals the results with that option
 *  selected. Options with no firms are missing. */
export interface FacetCounts {
  total: number
  network: Record<string, number>
  region: Record<string, number>
  type: Record<string, number>
  status: Record<string, number>
  service: Record<string, number>
}

export interface FilterOptions {
  query: string | null
  counts: FacetCounts
  network: NetworkOption[]
  region: string[]
  type: string[]
  status: string[]
  service: string[]
  active_only: { default: boolean }
  has_location: { values: boolean[]; default: boolean | null }
}

export interface Contact {
  address_type: string | null
  address_lines: string | null
  town: string | null
  postcode: string | null
  phone: string | null
  email: string | null
  website: string | null
  contact_name: string | null
}

export interface NetworkLink {
  /** Null when the network is unknown or not linked (see label). */
  frn: string | null
  name: string | null
  link_source: 'seed_frn' | 'seed_name_inferred' | null
  confirmed: boolean
  /** Shown as given, e.g. "inferred from name, unconfirmed". */
  label: string
  /** Firms linked to this network (as on its own page); null when unlinked.
   *  Missing from servers built before it was added. */
  member_count?: number | null
}

export interface Member {
  frn: string
  name: string | null
  type: string | null
  status: string | null
  active_state: ActiveState
  link_source: string
  link_label: string
}

export interface DataIssue {
  issue: string
  detail: string | null
}

export interface SeedEstimates {
  linkedin: string | null
  year_founded: number | null
  employee_count_estimate: string | number | null
  seed_latitude: number | null
  seed_longitude: number | null
  note: string
}

export interface Firm {
  frn: string
  name: string | null
  status: string | null
  status_label: string | null
  type: string | null
  seed_network_name: string | null
  companies_house_number: string | null
  is_network: boolean
  is_directly_authorised: boolean | null
  is_active: boolean | null
  active: boolean
  active_state: ActiveState
  client_facing_count: number | null
  client_facing_source: string
  postcode: string | null
  latitude: number | null
  longitude: number | null
  region: string | null
  district: string | null
  district_code: string | null
  has_location: boolean
  location_source: string | null
  fca_url: string | null
  source: string
  last_checked: string | null
  contacts: Contact[]
  services: string[]
  network: NetworkLink | null
  /** In-scope members only; `out_of_scope` counts the members left out. */
  members: { count: number; list: Member[]; out_of_scope?: number } | null
  /** False for a firm hidden by default: its services lack one of
   *  advisory, retirement planning and investment. */
  in_scope?: boolean
  /** The scope services it lacks (service codes); empty when in scope. */
  scope_missing?: string[]
  data_issues: DataIssue[]
  seed_estimates: SeedEstimates | null
}

// ---------- /api/map ----------

export interface MapFirmProps {
  frn: string
  name: string | null
  town: string | null
  type: string | null
  is_active: boolean | null
  active: boolean
  active_state: ActiveState
  network_frn: string | null
  /** Third-party seed estimate (a number or a band like "11-50"); never a
   *  client-facing count. */
  employee_count_estimate: string | number | null
  region: string | null
  /** ONS local authority district code, e.g. "E09000033". */
  district_code: string | null
}

export type MapResponse = FeatureCollection<Point, MapFirmProps>

// ---------- /api/areas ----------

/** Placed firms passing the filters, by region and by district. */
export interface AreasResponse {
  regions: { name: string; count: number }[]
  districts: { code: string; name: string | null; count: number }[]
}

// ---------- /api/overview ----------

export interface Fill {
  filled: number
  /** 0..1, three decimals. */
  share: number
}

export interface OverviewResponse {
  total: number
  by_type: { type: string | null; count: number }[]
  by_status: { status: string | null; count: number }[]
  /** "unknown" still counts as active. */
  by_active: { active: number; closed: number; unknown: number }
  top_networks: { network_frn: string; name: string | null; members: number }[]
  by_region: { region: string | null; count: number }[]
  placement: { placed: number; not_placed: number }
  contact_fill: { phone: Fill; email: Fill; website: Fill; postcode: Fill }
  /** Appointed representatives per network (top 10) and the running share
   *  of all linked ARs in the selection (0–1). */
  network_concentration: {
    linked_ars: number
    top: { network_frn: string; name: string | null; ars: number; cumulative_share: number }[]
  }
  /** Firms per region by type, largest (DA + AR) first; no region last. */
  region_by_type: { region: string | null; da: number; ar: number; network: number; total: number }[]
  /** Year founded (seed) by decade; `known` firms have one. */
  founded: { known: number; by_decade: { decade: number; count: number }[] }
  size: {
    /** Band labels, in order; the last is "Unknown" (no value). */
    bands: string[]
    /** False until any firm has an FCA client-facing count. */
    client_facing_available: boolean
    /** Seed estimate: never a client-facing count. */
    headcount: SizeMeasure
    client_facing: SizeMeasure
  }
}

/** Size aggregates for one measure. `known` = firms with a value; sums and
 *  averages cover those firms only. */
export interface SizeMeasure {
  known: number
  bands: { band: string; count: number }[]
  by_region: { region: string | null; firms: number; known: number; sum: number }[]
  by_network: { network_frn: string; name: string | null; firms: number; known: number; sum: number }[]
  by_type: { type: string | null; firms: number; known: number; sum: number; average: number | null }[]
  /** Firm counts per band (in `size.bands` order) per region. */
  bands_by_region: { region: string | null; counts: number[]; total: number }[]
}
