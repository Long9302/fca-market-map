/** A facet count; "…" while counts are loading. */
export function Count({ n }: { n: number | undefined }) {
  return <span className="facet-count">{n === undefined ? '…' : n.toLocaleString('en-GB')}</span>
}
