import { useEffect, useId, useRef, useState } from 'react'
import { type ColumnId, DEFAULT_COLUMNS, DEFAULT_DENSITY, type Density, OPTIONAL_COLUMNS, sameColumns } from './columns'

interface Props {
  columns: ColumnId[]
  density: Density
  onColumns: (cols: ColumnId[]) => void
  onDensity: (d: Density) => void
}

/** "Columns" button opening checkboxes for the optional columns, the row
 *  density, and Reset to default. Escape or a click outside closes it. */
export function ColumnsMenu({ columns, density, onColumns, onDensity }: Props) {
  const [open, setOpen] = useState(false)
  const wrap = useRef<HTMLDivElement>(null)
  const button = useRef<HTMLButtonElement>(null)
  const id = useId()

  useEffect(() => {
    if (!open) return
    const onDown = (e: PointerEvent) => {
      if (!wrap.current?.contains(e.target as Node)) setOpen(false)
    }
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setOpen(false)
        button.current?.focus()
      }
    }
    document.addEventListener('pointerdown', onDown)
    document.addEventListener('keydown', onKey)
    wrap.current?.querySelector<HTMLElement>('input')?.focus()
    return () => {
      document.removeEventListener('pointerdown', onDown)
      document.removeEventListener('keydown', onKey)
    }
  }, [open])

  const toggle = (c: ColumnId) =>
    onColumns(OPTIONAL_COLUMNS.map((o) => o.id).filter((x) => (x === c ? !columns.includes(c) : columns.includes(x))))
  const isDefault = sameColumns(columns, DEFAULT_COLUMNS) && density === DEFAULT_DENSITY
  const extra = columns.length

  return (
    <div className="columns-menu" ref={wrap}>
      <button
        ref={button}
        type="button"
        className="btn"
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-controls={open ? id : undefined}
        onClick={() => setOpen((o) => !o)}
      >
        Columns{extra > 0 && <span className="muted"> +{extra}</span>}
        <span aria-hidden="true">▾</span>
      </button>
      {open && (
        <div id={id} role="dialog" aria-label="Table columns and density" className="columns-pop">
          <fieldset>
            <legend>Add columns</legend>
            {OPTIONAL_COLUMNS.map((c) => (
              <label key={c.id} className="check">
                <input type="checkbox" checked={columns.includes(c.id)} onChange={() => toggle(c.id)} />
                <span>{c.label}</span>
              </label>
            ))}
          </fieldset>
          <fieldset>
            <legend>Density</legend>
            {(['compact', 'comfortable'] as const).map((d) => (
              <label key={d} className="check">
                <input type="radio" name={`${id}-density`} checked={density === d} onChange={() => onDensity(d)} />
                <span>{d === 'compact' ? 'Compact' : 'Comfortable'}</span>
              </label>
            ))}
          </fieldset>
          <button
            type="button"
            className="link-button columns-reset"
            disabled={isDefault}
            onClick={() => {
              onColumns(DEFAULT_COLUMNS)
              onDensity(DEFAULT_DENSITY)
            }}
          >
            Reset to default
          </button>
        </div>
      )}
    </div>
  )
}
