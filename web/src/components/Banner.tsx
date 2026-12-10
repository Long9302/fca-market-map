import { useMeta } from '../api/hooks'

/** Always-visible notice about where the data comes from. On the demo and
 *  mock databases it says, unmissably, that the data is invented. */
export function Banner() {
  const meta = useMeta()
  if (meta.data?.is_mock) {
    return (
      <p className="demo-strip" role="note" aria-label="Mock data">
        <strong>Mock FCA data: invented people and phone numbers</strong>
      </p>
    )
  }
  if (meta.data?.is_demo) {
    return (
      <p className="demo-strip" role="note" aria-label="Demo data">
        <strong>Demo data: invented firms and people.</strong> Not from the GTM seed or the FCA Register; every ID
        starts with DEMO.
      </p>
    )
  }
  return (
    <p className="info-strip" role="note">
      <span className="info-icon" aria-hidden="true">
        i
      </span>
      Data: internal GTM seed (December 2025). Not yet from the FCA Register. Internal use only.
    </p>
  )
}
