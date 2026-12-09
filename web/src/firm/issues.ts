import type { DataIssue } from '../api/types'

// Plain-language text for each data issue the build records
// (src/build/mod.rs and src/build/geocode.rs). Details are parsed where the
// build writes a known format; anything else is shown as given.

export function describeIssue({ issue, detail }: DataIssue): string {
  const d = detail ?? ''
  switch (issue) {
    case 'invalid_postcode':
      return `The seed's postcode “${d}” is not a valid UK postcode.`
    case 'multiple_postcodes':
      return `Lists more than one postcode (${d}); the first one found is used for the map.`
    case 'postcodes_far_apart': {
      const m = /^([\d.]+) km \((.+) to (.+)\)$/.exec(d)
      return m
        ? `Lists postcodes ${Math.round(Number(m[1]))} km apart (${m[2]} and ${m[3]}); map location may be wrong.`
        : `Lists postcodes far apart (${d}); map location may be wrong.`
    }
    case 'seed_location_over_1km':
      return `The seed's own coordinates are ${d} from its postcode; the postcode location is used.`
    case 'out_of_scope_services':
      return d === '(none)'
        ? 'Out of scope: the seed lists no services for this firm (advisory, retirement planning and investment are all needed).'
        : `Out of scope: the seed lists ${d.split(', ').map((s) => s.replaceAll('_', ' ').toLowerCase()).join(', ')}, not all of advisory, retirement planning and investment.`
    case 'network_self_reference':
      return `The seed gives the firm itself as its network (“${d}”), so its real network is unknown.`
    case 'network_name_unlinked': {
      const m = /^(.*) \(matches (\d+) network FRNs\)$/.exec(d)
      if (!m) return `The seed names a network that could not be linked: ${d}.`
      return Number(m[2]) === 0
        ? `The seed names the network “${m[1]}”, but no network firm has that name.`
        : `The seed names the network “${m[1]}”, which matches ${m[2]} network firms, so it isn't linked to any of them.`
    }
    case 'status_network_conflict': {
      const m = /^status: (.*); network: (.*)$/.exec(d)
      if (!m) return `Directly authorised but the seed also names a network (${d}).`
      const status = m[1] === '(none)' ? 'no status in the seed' : `status ${m[1]}`
      return `Directly authorised (${status}) but the seed also names a network, “${m[2]}”; one of the two is probably out of date.`
    }
    default:
      return d ? `${issue.replaceAll('_', ' ')}: ${d}` : issue.replaceAll('_', ' ')
  }
}
