// System preferences / light / dark theme. "System preferences" follows the
// computer's light/dark setting, live. The resolved theme is stamped on
// <html> as data-theme (index.html does this before first paint, so there's
// no flash); CSS variables in index.css hang off it.

import { useCallback, useSyncExternalStore } from 'react'

export type ThemeChoice = 'system' | 'light' | 'dark'
export type Theme = 'light' | 'dark'

export const THEME_KEY = 'fca-map-theme'
export const THEME_CHOICES: ThemeChoice[] = ['system', 'light', 'dark']
const DARK_QUERY = '(prefers-color-scheme: dark)'
const CHANGE = 'fca-map-theme-change'

const isChoice = (v: unknown): v is ThemeChoice => v === 'system' || v === 'light' || v === 'dark'

/** The saved choice; 'system' when none, unknown, or storage is blocked.
 *  A saved 'default' (an earlier option) is moved to 'system'. */
export function readChoice(): ThemeChoice {
  try {
    const v = window.localStorage.getItem(THEME_KEY)
    if (v === 'default') {
      saveChoice('system')
      return 'system'
    }
    return isChoice(v) ? v : 'system'
  } catch {
    return 'system'
  }
}

/** Saves the choice; storage failures (private mode, quota) are ignored. */
export function saveChoice(choice: ThemeChoice) {
  try {
    window.localStorage.setItem(THEME_KEY, choice)
  } catch {
    // The theme still applies for this page; it just isn't remembered.
  }
}

/** The computer's setting; dark when it can't be read. */
function systemTheme(): Theme {
  try {
    return window.matchMedia?.(DARK_QUERY).matches === false ? 'light' : 'dark'
  } catch {
    return 'dark'
  }
}

/** Light or dark for a choice ('system' follows the computer). */
export function resolveTheme(choice: ThemeChoice): Theme {
  return choice === 'system' ? systemTheme() : choice
}

/** Stamps the theme on <html> (CSS variables and native controls follow). */
export function applyTheme(theme: Theme) {
  const root = document.documentElement
  root.dataset.theme = theme
  root.style.colorScheme = theme
}

function subscribe(onChange: () => void) {
  // The computer's setting changed: follow it when the choice is 'system'.
  let mql: MediaQueryList | undefined
  try {
    mql = window.matchMedia?.(DARK_QUERY)
  } catch {
    mql = undefined
  }
  const onSystem = () => {
    if (readChoice() === 'system') applyTheme(systemTheme())
    onChange()
  }
  mql?.addEventListener?.('change', onSystem)
  window.addEventListener(CHANGE, onChange)
  // Another tab changed the choice.
  const onStorage = (e: StorageEvent) => {
    if (e.key !== THEME_KEY) return
    applyTheme(resolveTheme(readChoice()))
    onChange()
  }
  window.addEventListener('storage', onStorage)
  return () => {
    mql?.removeEventListener?.('change', onSystem)
    window.removeEventListener(CHANGE, onChange)
    window.removeEventListener('storage', onStorage)
  }
}

// One snapshot string so React compares by value.
const snapshot = () => `${readChoice()}:${resolveTheme(readChoice())}`

/** The current choice and resolved theme, and a setter that saves and applies it. */
export function useTheme(): { choice: ThemeChoice; theme: Theme; setChoice: (c: ThemeChoice) => void } {
  const [choice, theme] = useSyncExternalStore(subscribe, snapshot, () => 'system:dark').split(':') as [ThemeChoice, Theme]
  const setChoice = useCallback((c: ThemeChoice) => {
    saveChoice(c)
    applyTheme(resolveTheme(c))
    window.dispatchEvent(new Event(CHANGE))
  }, [])
  return { choice, theme, setChoice }
}
