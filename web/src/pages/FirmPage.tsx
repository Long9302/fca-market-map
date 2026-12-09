import { useFirm } from '../api/hooks'
import { ApiError } from '../api/client'
import { ContactSection } from '../firm/ContactSection'
import { FirmHeader } from '../firm/FirmHeader'
import { IssuesSection } from '../firm/IssuesSection'
import { LocationSection } from '../firm/LocationSection'
import { MembersSection, NetworkSection } from '../firm/NetworkSection'
import { RegisterPlaceholders } from '../firm/RegisterPlaceholders'
import { SeedEstimatesSection } from '../firm/SeedEstimatesSection'
import { ServicesSection } from '../firm/ServicesSection'
import { ResultsNav } from '../firm/ResultsNav'
import { currentResults } from '../resultsContext'
import { NotFound } from './NotFound'

export function FirmPage({ frn }: { frn: string }) {
  const firm = useFirm(frn)
  // Set only when opened from the results list (or stepped to from here).
  const ctx = currentResults()

  if (firm.isError && firm.error instanceof ApiError && firm.error.status === 404) {
    return <NotFound what={`No firm with FRN ${frn} in the data.`} />
  }
  return (
    <div className="firm-page">
      {ctx && <ResultsNav ctx={ctx} frn={frn} />}
      {firm.isPending && <p className="state">Loading firm {frn}…</p>}
      {firm.isError && <p className="state error">Could not load firm {frn}: {firm.error.message}</p>}
      {firm.data && (
        <>
          <FirmHeader firm={firm.data} />
          <IssuesSection issues={firm.data.data_issues} />
          <div className="cards">
            <ContactSection contacts={firm.data.contacts} firmName={firm.data.name} />
            <LocationSection firm={firm.data} />
            <NetworkSection firm={firm.data} />
            <ServicesSection services={firm.data.services} />
            <RegisterPlaceholders />
            <SeedEstimatesSection seed={firm.data.seed_estimates} firmName={firm.data.name} />
            {firm.data.members && <MembersSection members={firm.data.members} />}
          </div>
        </>
      )}
    </div>
  )
}
