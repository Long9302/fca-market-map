import { useState } from 'react'
import type { CheckIn, CheckInsResponse, ObsidianMeta } from '../api/types'
import { copyText } from '../clipboard'
import { Link } from '../components/Link'
import { ObsidianSource } from '../obsidian'
import { firmPath } from '../router'
import { fmt, longDate } from '../text'
import { emailText, feedbackEmail, mailtoHref } from './email'

/** "in 8 days", "today", "10 days ago". */
export function whenText(days: number): string {
  if (days === 0) return 'today'
  const n = Math.abs(days)
  const d = `${n} day${n === 1 ? '' : 's'}`
  return days > 0 ? `in ${d}` : `${d} ago`
}

/** Customers due for an anniversary check-in, soonest anniversary first. */
export function CheckIns({ data, obsidian }: { data: CheckInsResponse; obsidian?: ObsidianMeta }) {
  return (
    <>
      <div className="prospects-head">
        <div>
          <h3 id="prospects-title" className="panel-title">
            Check-ins
          </h3>
          <p className="prospects-count">
            <span className="tile-value">{fmt(data.count)}</span> {data.count === 1 ? 'customer' : 'customers'} to check in
            with
          </p>
          <ObsidianSource obsidian={obsidian} prefix="Obsidian: " />
        </div>
      </div>
      <ul className="prospect-rules" aria-label="Rules">
        <li>Obsidian customers</li>
        <li>A yearly anniversary of signing up within {data.window_days} days, before or after today</li>
      </ul>
      {data.count === 0 ? (
        <p className="muted small">No customers are due a check-in with these filters.</p>
      ) : (
        <div className="table-scroll">
          <div className="prospects-tools">
            <span className="muted small">By anniversary date</span>
          </div>
          <table className="prospect-table checkin-table" aria-label="Check-ins">
            <thead>
              <tr>
                <th scope="col">Firm</th>
                <th scope="col">Signed up</th>
                <th scope="col">Anniversary</th>
                <th scope="col" className="col-size">
                  Months
                </th>
                <th scope="col" className="col-size" title="Active advisers on Obsidian, of advisers on the FCA Register">
                  Obsidian / register advisers
                </th>
                <th scope="col">
                  <span className="visually-hidden">Feedback email</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {data.items.map((c) => (
                <tr key={c.frn}>
                  <td>
                    <Link href={firmPath(c.frn)}>{c.name ?? `FRN ${c.frn}`}</Link>
                  </td>
                  <td className="nowrap">{longDate(c.first_signed_up)}</td>
                  <td className="nowrap">
                    {longDate(c.anniversary)}{' '}
                    <span className="muted small">
                      ({c.years} year{c.years === 1 ? '' : 's'}, {whenText(c.days_until)})
                    </span>
                  </td>
                  <td className="col-size">{fmt(c.months)}</td>
                  <td className="col-size">{c.adoption}</td>
                  <td>
                    <FeedbackEmail customer={c} />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </>
  )
}

/** "Draft feedback email" (opens the user's email app with the draft; To
 *  left empty) and "Copy email". Customers only; nothing is sent. */
export function FeedbackEmail({ customer: c }: { customer: Pick<CheckIn, 'status' | 'name' | 'frn' | 'first_signed_up' | 'active_advisers'> }) {
  const [copied, setCopied] = useState<string | null>(null)
  if (c.status !== 'CUSTOMER') return null
  const email = feedbackEmail({
    firm_name: c.name ?? `FRN ${c.frn}`,
    signed_up: c.first_signed_up,
    active_advisers: c.active_advisers,
  })
  const name = c.name ?? `FRN ${c.frn}`
  return (
    <span className="checkin-actions">
      <a className="btn" href={mailtoHref(email)} aria-label={`Draft feedback email to ${name}`} title="Opens a draft in your email app. Nothing is sent.">
        Draft feedback email
      </a>
      <button
        type="button"
        className="btn"
        aria-label={`Copy feedback email for ${name}`}
        onClick={async () => setCopied((await copyText(emailText(email))) ? 'Copied' : "Couldn't copy")}
      >
        Copy email
      </button>
      {copied && (
        <span className="muted small" role="status">
          {copied}
        </span>
      )}
    </span>
  )
}
