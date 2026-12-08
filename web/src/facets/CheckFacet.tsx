import { CheckList, type CheckOption } from './CheckList'

interface Props {
  title: string
  options: CheckOption[]
  counts: Record<string, number> | undefined
  selected: string[]
  onChange: (selected: string[]) => void
  top?: number
}

export function CheckFacet({ title, selected, onChange, ...list }: Props) {
  return (
    <fieldset className="facet">
      <legend className="facet-title">
        {title}
        {selected.length > 0 && (
          <button type="button" className="link-button" onClick={() => onChange([])} aria-label={`Clear ${title} filter`}>
            clear
          </button>
        )}
      </legend>
      <CheckList selected={selected} onChange={onChange} {...list} />
    </fieldset>
  )
}
