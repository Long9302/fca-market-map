import type { DataIssue } from '../api/types'
import { describeIssue } from './issues'
import { Section } from './Section'

export function IssuesSection({ issues }: { issues: DataIssue[] }) {
  return (
    <Section title={issues.length ? `Data issues (${issues.length})` : 'Data issues'}>
      {issues.length === 0 ? (
        <p className="muted">No data issues recorded for this firm.</p>
      ) : (
        <ul className="issues">
          {issues.map((i, n) => (
            <li key={n} title={i.issue}>
              <span className="dot dot-warn" aria-hidden="true" />
              <span>{describeIssue(i)}</span>
            </li>
          ))}
        </ul>
      )}
    </Section>
  )
}
