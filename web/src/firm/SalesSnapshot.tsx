import type { Firm } from '../api/types'
import { Link } from '../components/Link'
import { firmPath } from '../router'
import { fmt } from '../text'
import { NotKnown, Row, Rows, Section } from './Section'

/** Other lines of business, in words. */
const OTHER: Record<string, string> = {
  ACCOUNTANT: 'accountancy',
  LEGAL: 'legal',
  SOFTWARE: 'software',
  CORPORATE_ADVISORY: 'corporate advisory',
}
/** The ones that make a firm "mixed". */
const MIXED = ['ACCOUNTANT', 'LEGAL', 'SOFTWARE']

const words = (codes: string[]) => codes.map((c) => OTHER[c] ?? c.toLowerCase().replaceAll('_', ' '))
const sentence = (s: string) => s.charAt(0).toUpperCase() + s.slice(1)

/** What a salesperson needs first: how many advisers, who decides, what
 *  kind of firm, how big, what else it does and how to reach it. */
export function SalesSnapshot({ firm }: { firm: Firm }) {
  const advisers = firm.advisers
  const other = firm.other_services ?? []
  const staff = firm.seed_estimates?.employee_count_estimate ?? null
  const has = (k: 'phone' | 'website') => firm.contacts.some((c) => c[k]?.trim())
  const reach = [
    { label: 'Phone', ok: has('phone') },
    { label: 'Website', ok: has('website') },
    { label: 'LinkedIn', ok: Boolean(firm.seed_estimates?.linkedin?.trim()) },
  ]

  return (
    <Section title="Sales snapshot">
      <div className="snapshot">
        <Rows>
          <Row label="Advisers">
            {advisers && advisers.count !== null ? (
              <span>
                {fmt(advisers.count)} {advisers.count === 1 ? 'adviser' : 'advisers'}{' '}
                <span className="muted small">(client-facing, FCA Register)</span>
              </span>
            ) : (
              <span className="muted">Awaiting FCA Register</span>
            )}
          </Row>
          <Row label="Who decides">
            <WhoDecides firm={firm} />
          </Row>
          <Row label="Advice focus">
            {firm.advice_focus === 'pure' ? (
              <span className="tag tag-pure">Pure advice</span>
            ) : firm.advice_focus === 'mixed' ? (
              <span>
                <span className="tag tag-mixed">Mixed</span> also{' '}
                {words(other.filter((s) => MIXED.includes(s))).join(', ')}
                <span className="muted small sheet-sub">Headcount may include non-advisers</span>
              </span>
            ) : (
              <NotKnown />
            )}
          </Row>
          <Row label="Size">
            {staff === null ? (
              <NotKnown />
            ) : (
              <span>
                {typeof staff === 'number' ? `${fmt(staff)} staff` : `${staff} staff`}{' '}
                <span className="muted small">(seed estimate)</span>
              </span>
            )}
          </Row>
          <Row label="Other lines of business">
            {other.length ? sentence(words(other).join(', ')) : <span className="muted">None</span>}
          </Row>
          <Row label="Reachability">
            <span className="reach" aria-label="Reachability">
              {reach.map((r) => (
                <span key={r.label} className={r.ok ? undefined : 'reach-no'}>
                  <span aria-hidden="true">{r.ok ? '✓' : '✗'}</span> {r.label}
                  <span className="visually-hidden">{r.ok ? ': yes' : ': no'}</span>
                </span>
              ))}
            </span>
          </Row>
          {advisers && advisers.list.length > 0 && (
            <Row label="Adviser names">
              <ul className="adviser-list" aria-label="Advisers">
                {advisers.list.map((a) => (
                  <li key={a.irn}>
                    {a.name ?? a.irn} <span className="muted small">· {a.roles.join(', ')}</span>
                  </li>
                ))}
              </ul>
            </Row>
          )}
        </Rows>
      </div>
    </Section>
  )
}

function WhoDecides({ firm }: { firm: Firm }) {
  if (firm.is_network) return <span>Decides for itself (a network)</span>
  if (firm.type === 'Directly authorised') return <span>Decides for itself</span>
  if (firm.type === 'Appointed Representative') {
    const n = firm.network
    const name = n?.name ?? firm.seed_network_name
    if (n?.frn) return <span>Buys through <Link href={firmPath(n.frn)}>{name ?? `FRN ${n.frn}`}</Link></span>
    return <span>Buys through {name ?? 'its network'}{n === null || !n.frn ? <span className="muted"> (not linked)</span> : null}</span>
  }
  return <NotKnown />
}
