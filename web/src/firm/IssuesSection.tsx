import type { DataIssue } from '../api/types'
import { describeIssue } from './issues'
import { Section } from './Section'

export function IssuesSection({ issues }: { issues: DataIssue[] }) {
  if (issues.length === 0) return null
  return (
    <Section title={`Data issues (${issues.length})`} className="card-issues">
      <ul className="issues">
        {issues.map((i, n) => (
          <li key={n} title={i.issue}>
            {describeIssue(i)}
          </li>
        ))}
      </ul>
    </Section>
  )
}
