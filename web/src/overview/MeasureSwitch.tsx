import { useId } from 'react'
import type { Measure } from '../filters'
import { MEASURES } from './measures'

interface Props {
  value: Measure
  onChange: (m: Measure) => void
  /** False until the FCA Register has adviser counts. */
  advisersAvailable: boolean
}

/** Advisers or headcount, for a whole overview section. The two are never
 *  mixed: a chart shows one or the other. */
export function MeasureSwitch({ value, onChange, advisersAvailable }: Props) {
  const name = useId()
  return (
    <div className="measure-switch" role="radiogroup" aria-label="Measure">
      {(['advisers', 'headcount'] as const).map((m) => {
        const disabled = m === 'advisers' && !advisersAvailable
        return (
          <label
            key={m}
            className={disabled ? 'seg seg-disabled' : value === m ? 'seg seg-on' : 'seg'}
            title={disabled ? 'Advisers: awaiting FCA Register' : undefined}
          >
            <input type="radio" name={name} checked={value === m} disabled={disabled} onChange={() => onChange(m)} />
            {disabled ? (
              <>
                Advisers<span className="seg-note">: awaiting FCA Register</span>
              </>
            ) : (
              MEASURES[m].name
            )}
          </label>
        )
      })}
    </div>
  )
}
