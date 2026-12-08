import type { ActiveState } from '../api/types'

/** "closed" or "unknown" badge; nothing for active firms. */
export function ActiveBadge({ state }: { state: ActiveState }) {
  if (state === 'active') return null
  const title =
    state === 'closed'
      ? 'No longer authorised'
      : 'Authorisation status unknown (counted as active)'
  return (
    <span className={`badge badge-${state}`} title={title}>
      {state}
    </span>
  )
}

/** Status label plus the closed/unknown badge. */
export function StatusBadge({ label, state }: { label: string | null; state: ActiveState }) {
  return (
    <span className="status">
      <span className={`badge badge-status badge-status-${state}`}>{label ?? 'No status in seed'}</span>
      <ActiveBadge state={state} />
    </span>
  )
}
