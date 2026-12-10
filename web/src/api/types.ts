import type { FeatureCollection, Point } from 'geojson'

// Types for the JSON returned by `fca-map serve` (src/serve/api.rs).

/** "active" for seed firms (closed ones aren't loaded); "unknown" for
 *  network stubs, whose status isn't in the seed. */
export type ActiveState = 'active' | 'unknown'

export interface SearchResult {
  frn: string
  name: string | null
  town: string | null
  postcode: string | null
  type: string | null
  status: string | null
  is_active: boolean | null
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
  /** Client-facing advisers from the FCA Register; null until counted. */
  advisers: number | null
  /** "pure" or "mixed"; null for network stubs. */
  advice_focus?: 'pure' | 'mixed' | null
  /** "Pure advice", "Advice + accountancy and legal", ... */
  advice_label?: string | null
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
  business: Record<string, number>
}

export interface FilterOptions {
  query: string | null
  counts: FacetCounts
  network: NetworkOption[]
  region: string[]
  type: string[]
  status: string[]
  service: string[]
  /** Advice focus options: pure / mixed with their labels. */
  business: { value: string; label: string }[]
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
  members: { count: number; list: Member[] } | null
  data_issues: DataIssue[]
  seed_estimates: SeedEstimates | null
  /** "pure" or "mixed"; null for network stubs. Missing from older servers. */
  advice_focus?: 'pure' | 'mixed' | null
  /** "Pure advice", or "Advice + " and the other businesses in plain words. */
  advice_label?: string | null
  /** Current client-facing people (FCA Register); count null when the firm
   *  has no role data (never the seed headcount). */
  advisers?: { count: number | null; source: string; list: Adviser[] }
  is_demo?: boolean
}

export interface Adviser {
  irn: string
  name: string | null
  roles: string[]
}

// ---------- /api/meta ----------

export interface Meta {
  is_demo: boolean
  /** Built from the local mock FCA Register: invented people and phones. */
  is_mock?: boolean
  movements_enabled: boolean
  movements_reason: string | null
  people: number
  snapshots: number
  /** Firms with an FCA adviser (client-facing) count: 0 until collected. */
  firms_with_advisers_counted: number
}

// ---------- /api/map ----------

export interface MapFirmProps {
  frn: string
  name: string | null
  town: string | null
  type: string | null
  is_active: boolean | null
  active_state: ActiveState
  network_frn: string | null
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

export interface Prospect {
  frn: string
  name: string | null
  town: string | null
  region: string | null
  /** FCA adviser count; null until the FCA Register is collected. */
  advisers: number | null
  phone: string | null
}

/** Best prospects: directly authorised with a phone; plus 2 or
 *  more advisers once adviser data exists (`by_advisers`). */
export interface BestProspects {
  count: number
  rules: string[]
  listed: number
  top: Prospect[]
  by_advisers: boolean
  filter: { prospects: true }
  /** This page (1-based) of `page_size`; `offset` firms come before it.
   *  Missing from older servers. */
  page?: number
  page_size?: number
  offset?: number
  page_count?: number
}

/** Size by advisers (FCA client-facing count); `available: false` and
 *  nothing else until the FCA Register has adviser counts. */
export interface FirmSize {
  available: boolean
  known: number
  bands?: { band: string; count: number }[]
  zero?: number
  unknown?: number
  by_region?: { region: string | null; firms: number; known: number; sum: number }[]
  by_network?: { network_frn: string; name: string | null; firms: number; known: number; sum: number }[]
}

export interface OverviewResponse {
  is_demo?: boolean
  firm_size?: FirmSize
  best_prospects?: BestProspects
  total: number
  by_type: { type: string | null; count: number }[]
  by_status: { status: string | null; count: number }[]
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
}

/** A firm near another, from /api/firms/{frn}/nearby. */
export interface NearbyFirm {
  frn: string
  name: string | null
  town: string | null
  type: string | null
  /** Straight-line distance, one decimal place. */
  distance_miles: number
}

export interface NearbyResponse {
  frn: string
  has_location: boolean
  radius_miles: number
  limit: number
  /** Nearest first, never the firm itself. */
  nearby: NearbyFirm[]
  /** For an appointed representative: its network's members nearby. */
  network: { frn: string; name: string | null; members: NearbyFirm[] } | null
}
