import type { Firm } from '../api/types'
import { BusinessSection } from './BusinessSection'
import { ContactSection } from './ContactSection'
import { FirmHeader } from './FirmHeader'
import { IssuesSection } from './IssuesSection'
import { LocationSection } from './LocationSection'
import { MembersSection } from './MembersSection'
import { registerSearchUrl } from './register'
import { SalesSnapshot } from './SalesSnapshot'
import { SeedEstimatesSection } from './SeedEstimatesSection'

/** The firm as one vertical list: header, then sections of label/value rows. */
export function FirmDetails({ firm }: { firm: Firm }) {
  return (
    <>
      <FirmHeader firm={firm} />
      <SalesSnapshot firm={firm} />
      <ContactSection contacts={firm.contacts} firmName={firm.name} />
      <LocationSection firm={firm} />
      <BusinessSection firm={firm} />
      <SeedEstimatesSection seed={firm.seed_estimates} firmName={firm.name} />
      <IssuesSection issues={firm.data_issues} />
      {firm.members && <MembersSection members={firm.members} />}
      <p className="sheet-line">
        <a href={registerSearchUrl(firm.frn)} target="_blank" rel="noopener noreferrer">
          View on FCA Register <span aria-hidden="true">↗</span>
          <span className="visually-hidden">(opens in a new tab)</span>
        </a>
      </p>
    </>
  )
}
