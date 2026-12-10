import { act, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { THEME_KEY, readChoice } from './theme'
import { ThemeSwitch } from './ThemeSwitch'
import indexHtml from '../../index.html?raw'

/** A controllable prefers-color-scheme: the computer's light/dark setting. */
function mockOs(initial: 'light' | 'dark') {
  let dark = initial === 'dark'
  const listeners = new Set<() => void>()
  vi.stubGlobal('matchMedia', (query: string) => ({
    get matches() {
      return query.includes('dark') ? dark : !dark
    },
    media: query,
    addEventListener: (_: string, fn: () => void) => listeners.add(fn),
    removeEventListener: (_: string, fn: () => void) => listeners.delete(fn),
  }))
  return {
    set(next: 'light' | 'dark') {
      dark = next === 'dark'
      act(() => listeners.forEach((fn) => fn()))
    },
  }
}

/** Runs index.html's inline theme script, as the browser does before first paint. */
function runIndexHtmlScript() {
  const script = indexHtml.match(/<script>([\s\S]*?)<\/script>/)?.[1]
  if (!script) throw new Error('no inline theme script in index.html')
  new Function(script)()
}

const theme = () => document.documentElement.dataset.theme
const choose = (label: 'System preferences' | 'Light' | 'Dark') => {
  fireEvent.click(screen.getByRole('button', { name: /^Theme:/ }))
  fireEvent.click(screen.getByRole('menuitemradio', { name: new RegExp(`^${label}`) }))
}

beforeEach(() => {
  localStorage.clear()
  delete document.documentElement.dataset.theme
})
afterEach(() => {
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

describe('theme switch', () => {
  it('offers System preferences, Light and Dark, and changes the theme', () => {
    mockOs('dark')
    render(<ThemeSwitch />)
    expect(screen.getByRole('button', { name: 'Theme: System preferences (dark)' })).toBeInTheDocument()

    fireEvent.click(screen.getByRole('button', { name: /^Theme:/ }))
    expect(screen.getAllByRole('menuitemradio').map((b) => b.textContent?.replace('✓', ''))).toEqual([
      'System preferences',
      'Light',
      'Dark',
    ])
    fireEvent.keyDown(document, { key: 'Escape' })

    choose('Light')
    expect(theme()).toBe('light')
    expect(document.documentElement.style.colorScheme).toBe('light')
    expect(screen.getByRole('button', { name: 'Theme: Light' })).toBeInTheDocument()

    choose('Dark')
    expect(theme()).toBe('dark')
    fireEvent.click(screen.getByRole('button', { name: 'Theme: Dark' }))
    expect(screen.getByRole('menuitemradio', { name: 'Dark' })).toHaveAttribute('aria-checked', 'true')
    expect(screen.getByRole('menuitemradio', { name: 'Light' })).toHaveAttribute('aria-checked', 'false')
  })

  it('remembers the choice after a reload', () => {
    mockOs('dark')
    const { unmount } = render(<ThemeSwitch />)
    choose('Light')
    expect(localStorage.getItem(THEME_KEY)).toBe('light')
    unmount()

    // Reload: a fresh document, then index.html's script before React.
    delete document.documentElement.dataset.theme
    runIndexHtmlScript()
    expect(theme()).toBe('light')
    render(<ThemeSwitch />)
    expect(screen.getByRole('button', { name: 'Theme: Light' })).toBeInTheDocument()
  })

  it('System preferences follows the OS setting, and updates when it changes', () => {
    const os = mockOs('light')
    runIndexHtmlScript()
    expect(theme()).toBe('light')
    render(<ThemeSwitch />)
    expect(screen.getByRole('button', { name: 'Theme: System preferences (light)' })).toBeInTheDocument()

    os.set('dark')
    expect(theme()).toBe('dark')
    expect(screen.getByRole('button', { name: 'Theme: System preferences (dark)' })).toBeInTheDocument()

    // An explicit choice stops following the OS; going back follows it again.
    choose('Light')
    os.set('dark')
    expect(theme()).toBe('light')
    choose('System preferences')
    expect(theme()).toBe('dark')
    expect(localStorage.getItem(THEME_KEY)).toBe('system')
  })

  it('a new visitor starts on System preferences', () => {
    mockOs('light')
    runIndexHtmlScript()
    expect(theme()).toBe('light')
    expect(readChoice()).toBe('system')
    render(<ThemeSwitch />)
    fireEvent.click(screen.getByRole('button', { name: 'Theme: System preferences (light)' }))
    expect(screen.getByRole('menuitemradio', { name: 'System preferences' })).toHaveAttribute('aria-checked', 'true')
  })

  it.each(['default', 'system'])('a saved "%s" becomes System preferences', (saved) => {
    mockOs('light')
    localStorage.setItem(THEME_KEY, saved)
    runIndexHtmlScript()
    expect(theme()).toBe('light')
    expect(localStorage.getItem(THEME_KEY)).toBe('system')
    // Also when the app reads it first (e.g. a value saved by another tab).
    localStorage.setItem(THEME_KEY, saved)
    render(<ThemeSwitch />)
    expect(screen.getByRole('button', { name: 'Theme: System preferences (light)' })).toBeInTheDocument()
    expect(localStorage.getItem(THEME_KEY)).toBe('system')
  })

  it('blocked or broken storage never breaks the page', () => {
    mockOs('dark')
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('SecurityError')
    })
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('QuotaExceededError')
    })
    expect(() => runIndexHtmlScript()).not.toThrow()
    expect(theme()).toBe('dark')
    render(<ThemeSwitch />)
    choose('Light')
    expect(theme()).toBe('light')
  })

  it('ignores an unknown stored value', () => {
    mockOs('light')
    localStorage.setItem(THEME_KEY, 'purple')
    runIndexHtmlScript()
    expect(theme()).toBe('light')
    expect(readChoice()).toBe('system')
  })

  it('Escape closes the menu', () => {
    mockOs('dark')
    render(<ThemeSwitch />)
    fireEvent.click(screen.getByRole('button', { name: /^Theme:/ }))
    expect(screen.getByRole('menu')).toBeInTheDocument()
    fireEvent.keyDown(document, { key: 'Escape' })
    expect(screen.queryByRole('menu')).toBeNull()
  })
})
