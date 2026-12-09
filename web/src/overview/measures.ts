import type { Measure } from '../filters'

/** Each measure's name, unit and caveat: headcount always says it is the
 *  seed's estimate. */
export const MEASURES: Record<Measure, { name: string; unit: (n: number) => string; caveat: string }> = {
  advisers: {
    name: 'Advisers (FCA)',
    unit: (n) => (n === 1 ? 'adviser' : 'advisers'),
    caveat: 'Advisers: client-facing people on the FCA Register',
  },
  headcount: {
    name: 'Headcount (seed estimate)',
    unit: () => 'staff',
    caveat: 'Headcount: seed estimate, may include non-advisers',
  },
}
