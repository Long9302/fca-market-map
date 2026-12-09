import type { DataIssue } from '../api/types'
import { describeIssue } from './issues'
import { Section } from './Section'

export function IssuesSection({ issues }: { issues: DataIssue[] }) {
  if (issues.length === 0) return <p className="muted sheet-line">No data issues for this firm</p>
  return (
    <Section title="Data issues">
      <ul className="sheet-issues">
        {issues.map((i, n) => (
          <li key={n} title={i.issue}>
            <span className="dot dot-warn" aria-hidden="true" />
            <span>{describeIssue(i)}</span>
          </li>
        ))}
      </ul>
    </Section>
  )
}
