/** Always-visible notice about where the data comes from. */
export function Banner() {
  return (
    <p className="info-strip" role="note">
      <span className="info-icon" aria-hidden="true">
        i
      </span>
      Data: internal GTM seed (December 2025). Not yet from the FCA Register. Internal use only.
    </p>
  )
}
