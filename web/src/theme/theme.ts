// Default / light / dark theme. Default is the app's standard dark theme
// (it doesn't follow the computer's setting). The resolved theme is stamped
// on <html> as data-theme (index.html does this before first paint, so
// there's no flash); CSS variables in index.css hang off it.

import { useCallback, useSyncExternalStore } from 'react'

export type ThemeChoice = 'default' | 'light' | 'dark'
export type Theme = 'light' | 'dark'

export const THEME_KEY = 'fca-map-theme'
export const THEME_CHOICES: ThemeChoice[] = ['default', 'light', 'dark']
const CHANGE = 'fca-map-theme-change'

const isChoice = (v: unknown): v is ThemeChoice => v === 'default' || v === 'light' || v === 'dark'

/** The saved choice; 'default' when none, unknown, or storage is blocked.
 *  A saved 'system' (the old option) is moved to 'default'. */
export function readChoice(): ThemeChoice {
  try {
    const v = window.localStorage.getItem(THEME_KEY)
    if (v === 'system') {
      saveChoice('default')
      return 'default'
    }
    return isChoice(v) ? v : 'default'
  } catch {
    return 'default'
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

/** Light or dark for a choice (Default is dark). */
export function resolveTheme(choice: ThemeChoice): Theme {
  return choice === 'light' ? 'light' : 'dark'
}

/** Stamps the theme on <html> (CSS variables and native controls follow). */
export function applyTheme(theme: Theme) {
  const root = document.documentElement
  root.dataset.theme = theme
  root.style.colorScheme = theme
}

function subscribe(onChange: () => void) {
  window.addEventListener(CHANGE, onChange)
  // Another tab changed the choice.
  const onStorage = (e: StorageEvent) => {
    if (e.key !== THEME_KEY) return
    applyTheme(resolveTheme(readChoice()))
    onChange()
  }
  window.addEventListener('storage', onStorage)
  return () => {
    window.removeEventListener(CHANGE, onChange)
    window.removeEventListener('storage', onStorage)
  }
}

// One snapshot string so React compares by value.
const snapshot = () => `${readChoice()}:${resolveTheme(readChoice())}`

/** The current choice and resolved theme, and a setter that saves and applies it. */
export function useTheme(): { choice: ThemeChoice; theme: Theme; setChoice: (c: ThemeChoice) => void } {
  const [choice, theme] = useSyncExternalStore(subscribe, snapshot, () => 'default:dark').split(':') as [ThemeChoice, Theme]
  const setChoice = useCallback((c: ThemeChoice) => {
    saveChoice(c)
    applyTheme(resolveTheme(c))
    window.dispatchEvent(new Event(CHANGE))
  }, [])
  return { choice, theme, setChoice }
}
