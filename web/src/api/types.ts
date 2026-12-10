import type { FeatureCollection, Point } from 'geojson'

// Types for the JSON returned by `fca-map serve` (src/serve/api.rs).

/** "active" for seed firms (closed ones aren't loaded); "unknown" for
 *  network stubs, whose status isn't in the seed. */
export type ActiveState = 'active' | 'unknown'

/** Size by firm type: a network by member firms (current appointed
 *  representatives in the data), any other firm by advisers. */
export type Size =
  | {
      kind: 'network'
      members: number
      /** Advisers counted across the members; null when none is. */
      member_advisers: number | null
      text: string
      secondary: string | null
    }
  | {
      kind: 'firm'
      advisers: number | null
      source: string | null
      /** "unconfirmed" while the count comes from workplace location. */
      source_label: string | null
      text: string
    }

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
  match: 'frn' | 'name' | 'postcode' | 'town' | 'other_name' | 'word' | 'text' | null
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
  /** Size by firm type; missing from older servers. */
  size?: Size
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
  /** People matching the text (FCA Register): at most 10. Missing from
   *  older servers; empty without register data or a query. */
  people?: PersonHit[]
  people_total?: number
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
  service: Record<string, number>
  business: Record<string, number>
  /** customer, signing_up, former, none, unknown. Missing from older servers. */
  obsidian?: Record<string, number>
}

export interface FilterOptions {
  query: string | null
  counts: FacetCounts
  network: NetworkOption[]
  region: string[]
  type: string[]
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
  link_source: 'fca_ar' | 'seed_frn' | 'seed_name_inferred' | null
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
  /** The rest are missing from older servers; empty or null without FCA
   *  Register data (the seed version), so their sections hide. */
  size?: Size
  /** ISO date. */
  authorised_since?: string | null
  /** Current names other than the firm's own. */
  trading_names?: { name: string; type: string | null; effective_from: string | null }[]
  permissions?: Permission[]
  people?: FirmPeople | null
  /** Null when the database has no Obsidian status for the firm. */
  obsidian?: FirmObsidian | null
  /** Network links from the AR lists, with their dates; empty on the seed. */
  network_history?: NetworkHistory[]
  /** FCA Register disciplinary records (collect --extras); empty when none. */
  disciplinary?: Record<string, unknown>[]
}

export interface NetworkHistory {
  network_frn: string
  network_name: string
  status: string | null
  effective_from: string | null
  effective_to: string | null
  current: boolean
  /** False: the network isn't a firm in the data (no page). */
  loaded: boolean
}

// ---------- /api/people/{irn} ----------

export interface PersonFirm {
  frn: string
  name: string | null
  type: string | null
  status: string | null
  customer_facing: boolean
  effective_from: string | null
  effective_to: string | null
  current: boolean
  /** False: the firm is outside the map's scope (no firm page). */
  loaded: boolean
}

export interface Person {
  irn: string
  name: string | null
  status: string | null
  workplace_firm: string | null
  workplace_location: string | null
  firms: PersonFirm[]
}

/** A person in search results. */
export interface PersonHit {
  irn: string
  name: string | null
  status: string | null
  firms: { frn: string; name: string | null; current: boolean }[]
}

export interface Permission {
  /** In plain words, e.g. "Advising on investments". */
  plain: string
  /** As on the register. */
  name: string
  status: string | null
  effective_from: string | null
  customer_types: string[]
  investment_types: string[]
}

export interface FirmPeople {
  /** People listed for the firm on the register. */
  listed: number
  /** Each person once; missing from older servers. */
  list?: { irn: string; name: string | null; status: string | null; customer_facing: boolean }[]
  /** Of those, "Approved by regulator". */
  approved: number
  customer_facing: number | null
  /** "customer-facing (from workplace location, unconfirmed)". */
  customer_facing_label: string
  customer_facing_source: string | null
}

export interface Adviser {
  irn: string
  name: string | null
  /** Null entries when the register gives no role name (the mock). */
  roles: (string | null)[]
}

// ---------- /api/meta ----------

/** The Obsidian customer list behind this database: fetched by this build
 *  (ok), kept from the previous build after a failed fetch (stale), not
 *  loaded at all so every firm is UNKNOWN (unknown), or not set up (off). */
export interface ObsidianMeta {
  state: 'ok' | 'stale' | 'unknown' | 'off'
  /** Where the list came from: mock, file or metabase; null when off. */
  source?: 'mock' | 'file' | 'metabase' | string | null
  /** When the list in use was fetched (ISO date-time). */
  as_of: string | null
  /** Why the latest fetch failed. */
  error: string | null
  is_mock?: boolean
}

/** A firm's row in the Obsidian customer list. */
export interface FirmObsidian {
  status: 'CUSTOMER' | 'SIGNING_UP' | 'FORMER' | 'NONE' | 'UNKNOWN' | string
  firm_count: number
  active_adviser_count: number
  first_signed_up: string | null
  /** A member's network and its status (null for networks and unlinked firms). */
  network?: { frn: string; name: string | null; status: string | null } | null
  /** Customers in the same network (members, or a network's own members). */
  network_coverage?: { network_frn: string; name: string | null; firms: number; customers: number } | null
  /** Customers within `miles` (placed firms only). */
  nearby_customers?: { count: number; miles: number } | null
}

export interface Meta {
  is_demo: boolean
  /** Missing from older servers. */
  obsidian?: ObsidianMeta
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
  /** "6 advisers (unconfirmed)", "12 member firms"; missing from older servers. */
  size?: string
  size_value?: number | null
  /** The ring: customer, signing_up or former; null otherwise. */
  obsidian?: 'customer' | 'signing_up' | 'former' | null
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
  /** Missing from older servers. */
  size?: Size
  /** Expand: active Obsidian advisers, and register advisers minus those. */
  obsidian_advisers?: number
  gap?: number
  /** Win back: when it first signed up. */
  first_signed_up?: string | null
  /** Best prospects: DA or AR, and an AR's network. */
  type?: 'DA' | 'AR' | null
  network?: { frn: string; name: string | null } | null
}

/** Which prospect list: best prospects, win back or expand. */
export type ProspectKind = 'true' | 'winback' | 'expand'

/** Best prospects: directly authorised with a phone; plus 2 or
 *  more advisers once adviser data exists (`by_advisers`). */
/** Best prospects narrowed to directly authorised firms or ARs. */
export type ProspectType = 'da' | 'ar'

export interface BestProspects {
  count: number
  rules: string[]
  listed: number
  top: Prospect[]
  by_advisers: boolean
  filter: { prospects: true | 'winback' | 'expand' }
  /** Known Obsidian customers are left out (the list was loaded). */
  customers_excluded?: boolean
  kind?: ProspectKind
  /** The All / DA / AR switch: which type is shown (null: all), and how
   *  many of each pass the rules. */
  prospect_type?: ProspectType | null
  by_type?: { da: number; ar: number }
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

export interface NetworkChangeBlock {
  /** Firms in the selection; equals the list with `filter` added. */
  count: number
  months: number
  /** The window: after `since`, up to `until` (the latest date of its
   *  kind in the AR lists). ISO dates. */
  since: string | null
  until: string | null
  examples: { frn: string; name: string | null; network_frn: string; network_name: string; date: string | null }[]
  /** On the AR lists in the window but not loaded firms: not counted. */
  not_loaded: number
  filter: { network_change: string }
}

export interface NetworkChanges {
  available: boolean
  joined?: NetworkChangeBlock
  left?: NetworkChangeBlock
}

export interface OverviewResponse {
  is_demo?: boolean
  /** Missing from older servers; `available: false` without AR lists. */
  network_changes?: NetworkChanges
  firm_size?: FirmSize
  best_prospects?: BestProspects
  /** Former customers, and customers with advisers to add. */
  win_back?: BestProspects
  expand?: BestProspects
  obsidian?: ObsidianOverview
  total: number
  by_type: { type: string | null; count: number }[]
  by_status: { status: string | null; count: number }[]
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

/** One area's Obsidian coverage: customers / firms. */
export interface Coverage {
  firms: number
  customers: number
  share: number
}

/** The overview's Obsidian block. */
export interface ObsidianOverview {
  /** False when there is no customer list (off, or UNKNOWN). */
  available: boolean
  by_status: { value: string; label: string; count: number }[]
  firms: number
  customers: number
  share: number
  /** Largest white space (firms that aren't customers) first. */
  coverage_by_region: (Coverage & { region: string | null })[]
  coverage_by_network: (Coverage & { network_frn: string; name: string | null })[]
  /** Onboarded FRNs not found in the FCA data. */
  unmatched: number
}

// ---------- /api/notifications ----------

export interface NotificationEvent {
  id: number
  name: string
  date: string
  town: string | null
  postcode: string | null
  latitude: number | null
  longitude: number | null
  url: string | null
}

/** A piece of a notification's title or detail; a firm, person or event
 *  town carries the id the page links. */
export interface TextPart {
  text: string
  frn?: string
  irn?: string
  event?: number
}

export interface NotificationItem {
  id: number
  type: string
  /** ISO date: when it happened (or was found). */
  date: string
  firm_frn: string | null
  firm_name: string | null
  other_frn: string | null
  other_name: string | null
  irn: string | null
  title: string
  detail: string | null
  region: string | null
  network_frn: string | null
  network_name: string | null
  /** "Mock FCA data, Nov vs Dec snapshot", "Metabase mock", "Sample events list". */
  source: string
  event: NotificationEvent | null
  /** The title as parts (null from older servers: use title). */
  title_parts?: TextPart[] | null
  detail_parts?: TextPart[] | null
}

export interface NotificationType {
  type: string
  label: string
  /** Names advisers: only served with adviser moves enabled. */
  person_level: boolean
}

export interface NotificationsResponse {
  /** The FCA Register snapshots compared; null without two. */
  snapshots: { previous: string; latest: string } | null
  reason: string | null
  moves_enabled: boolean
  moves_reason: string | null
  types: NotificationType[]
  items: NotificationItem[]
  /** Person-level items left out because adviser moves are off. */
  hidden: number
}

// ---------- /api/checkins ----------

export interface CheckIn {
  frn: string
  name: string | null
  status: string
  first_signed_up: string
  months: number
  /** The anniversary nearest today (ISO). */
  anniversary: string
  years: number
  /** Negative once it has passed. */
  days_until: number
  active_advisers: number
  register_advisers: number | null
  /** "4 of 12 advisers", or "4 advisers" without a register count. */
  adoption: string
}

export interface CheckInsResponse {
  today: string
  window_days: number
  customers_known: boolean
  count: number
  items: CheckIn[]
}
