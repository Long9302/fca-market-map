import type { Firm } from '../api/types'
import { BriefActions } from './BriefActions'
import { BusinessSection, PermissionsSection } from './BusinessSection'
import { ContactSection } from './ContactSection'
import { FirmHeader } from './FirmHeader'
import { IssuesSection } from './IssuesSection'
import { DisciplinarySection, NetworkHistorySection, PeopleSection } from './RegisterSections'
import { LocationSection } from './LocationSection'
import { MembersSection } from './MembersSection'
import { NearbySection } from './NearbySection'
import { registerSearchUrl } from './register'
import { SalesSnapshot } from './SalesSnapshot'
import { SeedEstimatesSection } from './SeedEstimatesSection'
import { TalkingPoints } from './TalkingPoints'

/** The firm as a call brief: header with a summary, actions, talking
 *  points, then sections of label/value rows. `nearby`: with the Nearby
 *  section (it fetches, so the firm page turns it on). */
export function FirmDetails({ firm, nearby = false }: { firm: Firm; nearby?: boolean }) {
  return (
    <>
      <FirmHeader firm={firm} />
      <BriefActions firm={firm} />
      <TalkingPoints firm={firm} />
      <SalesSnapshot firm={firm} />
      <ContactSection contacts={firm.contacts} frn={firm.frn} firmName={firm.name} />
      <LocationSection firm={firm} />
      {nearby && <NearbySection firm={firm} />}
      <BusinessSection firm={firm} />
      <PermissionsSection permissions={firm.permissions} />
      <NetworkHistorySection firm={firm} />
      <PeopleSection firm={firm} />
      <DisciplinarySection firm={firm} />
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
