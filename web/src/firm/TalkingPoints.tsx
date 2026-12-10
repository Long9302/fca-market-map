import type { Firm } from '../api/types'
import { Section } from './Section'
import { talkingPoints } from './talkingPointRules'

/** What to bring up on the call, each with the fact it comes from. Hidden
 *  when no rule applies. */
export function TalkingPoints({ firm }: { firm: Firm }) {
  const points = talkingPoints(firm)
  if (points.length === 0) return null
  return (
    <Section title="Talking points">
      <ul className="talking-points" aria-label="Talking points">
        {points.map((p) => (
          <li key={p.id} data-rule={p.id}>
            <span>{p.say}</span> <span className="muted small">({p.fact})</span>
          </li>
        ))}
      </ul>
    </Section>
  )
}
