import { fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { THEME_KEY, readChoice } from './theme'
import { ThemeSwitch } from './ThemeSwitch'
import indexHtml from '../../index.html?raw'

/** The computer set to light: Default must ignore it. */
function osIsLight() {
  vi.stubGlobal('matchMedia', (query: string) => ({
    matches: query.includes('light'),
    media: query,
    addEventListener: () => {},
    removeEventListener: () => {},
  }))
}

/** Runs index.html's inline theme script, as the browser does before first paint. */
function runIndexHtmlScript() {
  const script = indexHtml.match(/<script>([\s\S]*?)<\/script>/)?.[1]
  if (!script) throw new Error('no inline theme script in index.html')
  new Function(script)()
}

const theme = () => document.documentElement.dataset.theme
const choose = (label: 'Default' | 'Light' | 'Dark') => {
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
  it('changes the theme', () => {
    render(<ThemeSwitch />)
    expect(screen.getByRole('button', { name: 'Theme: Default' })).toBeInTheDocument()

    choose('Light')
    expect(theme()).toBe('light')
    expect(document.documentElement.style.colorScheme).toBe('light')
    expect(screen.getByRole('button', { name: 'Theme: Light' })).toBeInTheDocument()

    choose('Dark')
    expect(theme()).toBe('dark')
    fireEvent.click(screen.getByRole('button', { name: 'Theme: Dark' }))
    expect(screen.getByRole('menuitemradio', { name: 'Dark' })).toHaveAttribute('aria-checked', 'true')
    expect(screen.getByRole('menuitemradio', { name: 'Light' })).toHaveAttribute('aria-checked', 'false')
    expect(screen.getAllByRole('menuitemradio').map((b) => b.textContent?.replace('✓', ''))).toEqual([
      'Default',
      'Light',
      'Dark',
    ])

    fireEvent.keyDown(document, { key: 'Escape' })
    choose('Default')
    expect(theme()).toBe('dark')
    expect(localStorage.getItem(THEME_KEY)).toBe('default')
    expect(screen.getByRole('button', { name: 'Theme: Default' })).toBeInTheDocument()
  })

  it('remembers the choice after a reload', () => {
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

  it('a new visitor gets Default: dark, even when the computer is set to light', () => {
    osIsLight()
    runIndexHtmlScript()
    expect(theme()).toBe('dark')
    expect(readChoice()).toBe('default')
    render(<ThemeSwitch />)
    expect(screen.getByRole('button', { name: 'Theme: Default' })).toBeInTheDocument()
    expect(theme()).toBe('dark')
  })

  it('a saved "System" becomes Default', () => {
    osIsLight()
    localStorage.setItem(THEME_KEY, 'system')
    runIndexHtmlScript()
    expect(theme()).toBe('dark')
    expect(localStorage.getItem(THEME_KEY)).toBe('default')
    // Also when the app reads it first (e.g. a value saved by another tab).
    localStorage.setItem(THEME_KEY, 'system')
    render(<ThemeSwitch />)
    expect(screen.getByRole('button', { name: 'Theme: Default' })).toBeInTheDocument()
    expect(localStorage.getItem(THEME_KEY)).toBe('default')
    fireEvent.click(screen.getByRole('button', { name: 'Theme: Default' }))
    expect(screen.getByRole('menuitemradio', { name: 'Default' })).toHaveAttribute('aria-checked', 'true')
  })

  it('blocked or broken storage never breaks the page', () => {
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
    osIsLight()
    localStorage.setItem(THEME_KEY, 'purple')
    runIndexHtmlScript()
    expect(theme()).toBe('dark')
    expect(readChoice()).toBe('default')
  })

  it('Escape closes the menu', () => {
    render(<ThemeSwitch />)
    fireEvent.click(screen.getByRole('button', { name: /^Theme:/ }))
    expect(screen.getByRole('menu')).toBeInTheDocument()
    fireEvent.keyDown(document, { key: 'Escape' })
    expect(screen.queryByRole('menu')).toBeNull()
  })
})
