// Talking points for the call brief. Each rule says when it applies, the
// fact it comes from (shown next to it) and what to say. Facts only: a rule
// applies only when the data says so. Edit, add or remove rules here.

import type { Firm } from '../api/types'
import { visibleServices } from '../text'

export interface TalkingPoint {
  /** The fact from the data, e.g. "Offers mortgages". */
  fact: string
  /** What to say. */
  say: string
}

interface Rule {
  id: string
  /** The fact, when it holds for this firm; null when it doesn't. */
  fact: (firm: Firm) => string | null
  say: string
}

const offers = (code: string, fact: string) => (f: Firm) => (visibleServices(f.services).includes(code) ? fact : null)

export const RULES: Rule[] = [
  { id: 'mortgages', fact: offers('MORTGAGES', 'Offers mortgages'), say: 'Mention the mortgage advice workflow.' },
  { id: 'protection', fact: offers('INSURANCE', 'Offers insurance / protection'), say: 'Mention protection.' },
  {
    id: 'corporate',
    fact: offers('CORPORATE_ADVISORY', 'Offers corporate advisory'),
    say: 'Mention workplace pensions and employee benefits.',
  },
  {
    id: 'ar',
    fact: (f) =>
      f.type === 'Appointed Representative'
        ? `Appointed representative${f.network?.name ? ` of ${f.network.name}` : ''}`
        : null,
    say: 'Ask whether the network chooses their software.',
  },
  {
    id: 'da',
    fact: (f) => (f.type === 'Directly authorised' && !f.is_network ? 'Directly authorised' : null),
    say: 'The firm chooses its own software.',
  },
  {
    id: 'mixed',
    fact: (f) => (f.advice_focus === 'mixed' ? (f.advice_label?.trim() || 'Advice plus other services') : null),
    say: 'Advice is one part of the business; ask who decides on software.',
  },
]

/** The talking points that apply to this firm, in rule order. */
export function talkingPoints(firm: Firm): (TalkingPoint & { id: string })[] {
  return RULES.flatMap((r) => {
    const fact = r.fact(firm)
    return fact ? [{ id: r.id, fact, say: r.say }] : []
  })
}
