import { useEffect, useId, useRef, useState } from 'react'
import { THEME_CHOICES, type Theme, type ThemeChoice, useTheme } from './theme'

const LABEL: Record<ThemeChoice, string> = { light: 'Light', dark: 'Dark', system: 'System' }

function Sun() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round">
      <circle cx="8" cy="8" r="3" />
      <path d="M8 1.5v1.6M8 12.9v1.6M1.5 8h1.6M12.9 8h1.6M3.4 3.4l1.1 1.1M11.5 11.5l1.1 1.1M3.4 12.6l1.1-1.1M11.5 4.5l1.1-1.1" />
    </svg>
  )
}
function Moon() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinejoin="round">
      <path d="M13.5 9.6A5.6 5.6 0 0 1 6.4 2.5a5.6 5.6 0 1 0 7.1 7.1Z" />
    </svg>
  )
}
const Icon = ({ theme }: { theme: Theme }) => (theme === 'light' ? <Sun /> : <Moon />)

/** Sun/moon button in the top bar opening Light / Dark / System. */
export function ThemeSwitch() {
  const { choice, theme, setChoice } = useTheme()
  const [open, setOpen] = useState(false)
  const wrap = useRef<HTMLDivElement>(null)
  const button = useRef<HTMLButtonElement>(null)
  const menuId = useId()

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
    // Focus the checked option.
    wrap.current?.querySelector<HTMLElement>('[aria-checked="true"]')?.focus()
    return () => {
      document.removeEventListener('pointerdown', onDown)
      document.removeEventListener('keydown', onKey)
    }
  }, [open])

  const onMenuKey = (e: React.KeyboardEvent) => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return
    e.preventDefault()
    const items = [...(wrap.current?.querySelectorAll<HTMLElement>('[role="menuitemradio"]') ?? [])]
    const i = items.indexOf(document.activeElement as HTMLElement)
    items[(i + (e.key === 'ArrowDown' ? 1 : items.length - 1)) % items.length]?.focus()
  }

  const summary = choice === 'system' ? `System (${LABEL[theme].toLowerCase()})` : LABEL[choice]
  return (
    <div className="theme-switch" ref={wrap}>
      <button
        ref={button}
        type="button"
        className="icon-button"
        aria-label={`Theme: ${summary}`}
        title={`Theme: ${summary}`}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        onClick={() => setOpen((o) => !o)}
      >
        <Icon theme={theme} />
      </button>
      {open && (
        <div id={menuId} role="menu" aria-label="Theme" className="theme-menu" onKeyDown={onMenuKey}>
          {THEME_CHOICES.map((c) => (
            <button
              key={c}
              type="button"
              role="menuitemradio"
              aria-checked={choice === c}
              className="theme-option"
              onClick={() => {
                setChoice(c)
                setOpen(false)
                button.current?.focus()
              }}
            >
              <span className="theme-check" aria-hidden="true">{choice === c ? '✓' : ''}</span>
              {LABEL[c]}
              {c === 'system' && <span className="muted small"> · follows your computer</span>}
            </button>
          ))}
        </div>
      )}
    </div>
  )
}
