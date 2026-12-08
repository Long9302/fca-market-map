import type { NetworkOption } from '../api/types'
import { normalise } from './match'
import type { CheckOption } from './CheckList'

/** Network checkbox options. The FRN is shown when names clash (several
 *  "Quilter" networks), or when a shared link names an unknown FRN. */
export function networkOptions(networks: NetworkOption[], selected: string[]): CheckOption[] {
  // Names compared without a trailing "(FRN)", which the build adds to some.
  const base = (name: string) => normalise(name.replace(/\s*\(\d+\)\s*$/, ''))
  const seen = new Map<string, number>()
  for (const n of networks) {
    const key = base(n.name ?? '')
    seen.set(key, (seen.get(key) ?? 0) + 1)
  }
  const opts: CheckOption[] = networks.map((n) => {
    const clash = n.name !== null && (seen.get(base(n.name)) ?? 0) > 1
    return {
      value: n.frn,
      label: n.name ?? `FRN ${n.frn}`,
      // Skip the FRN when the name already ends with it.
      detail: clash && !n.name!.includes(n.frn) ? `FRN ${n.frn}` : undefined,
    }
  })
  for (const frn of selected) {
    if (!opts.some((o) => o.value === frn)) opts.push({ value: frn, label: `FRN ${frn}` })
  }
  return opts
}

/** Display name for a network FRN (applied-filter chips). */
export function networkLabel(opts: CheckOption[], frn: string): string {
  const o = opts.find((x) => x.value === frn)
  return o ? (o.detail ? `${o.label} (${o.detail})` : o.label) : `FRN ${frn}`
}
