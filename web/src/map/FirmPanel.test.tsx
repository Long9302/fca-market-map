/// <reference types="node" />
import { act, fireEvent, render, renderHook, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { MapFirmProps } from '../api/types'
import { readFileSync } from 'node:fs'
import { FirmPanel } from './FirmPanel'
import { panelRows } from './panelRows'
import { OPEN_DELAY_MS, useHoverPanel } from './useHoverPanel'

function firm(i: number, over: Partial<MapFirmProps> = {}): MapFirmProps {
  return {
    frn: String(500000 + i),
    name: `Firm ${String(i).padStart(2, '0')} Ltd`,
    town: 'Leeds',
    type: 'Directly authorised',
    is_active: true,
    active_state: 'active',
    network_frn: null,
    region: 'Yorkshire and The Humber',
    district_code: 'E08000035',
    ...over,
  }
}

// 25 firms in reverse name order, so sorting is visible.
const FIRMS = Array.from({ length: 25 }, (_, i) => firm(25 - i))

const noop = () => {}
const renderPanel = (firms: MapFirmProps[], extra: Partial<Parameters<typeof FirmPanel>[0]> = {}) =>
  render(
    <FirmPanel
      title={`${firms.length} firms here`}
      firms={firms}
      pinned={false}
      onClose={noop}
      onZoom={noop}
      onPointerEnter={noop}
      onPointerLeave={noop}
      {...extra}
    />,
  )

describe('panelRows', () => {
  it('sorts by name and keeps the first 20, counting the rest', () => {
    const { rows, more } = panelRows(FIRMS)
    expect(rows).toHaveLength(20)
    expect(more).toBe(5)
    expect(rows[0].name).toBe('Firm 01 Ltd')
    expect(rows[19].name).toBe('Firm 20 Ltd')
  })

  it('puts unnamed firms last and sorts numbers naturally', () => {
    const { rows } = panelRows([firm(1, { name: null }), firm(2, { name: 'Firm 10' }), firm(3, { name: 'firm 9' })])
    expect(rows.map((r) => r.name)).toEqual(['firm 9', 'Firm 10', null])
  })
})

describe('cluster panel', () => {
  it('25 firms: 20 rows and "and 5 more"', () => {
    renderPanel(FIRMS)
    const list = screen.getByRole('list')
    expect(within(list).getAllByRole('listitem')).toHaveLength(20)
    expect(screen.getByText('and 5 more')).toBeInTheDocument()
  })

  it('rows show name (linking to the firm), town, type and status dot + text', () => {
    renderPanel(FIRMS)
    const first = within(screen.getByRole('list')).getAllByRole('listitem')[0]
    const link = within(first).getByRole('link', { name: 'Firm 01 Ltd' })
    expect(link).toHaveAttribute('href', '/firm/500001')
    expect(first).toHaveTextContent('Leeds · Directly authorised')
    expect(first).toHaveTextContent('Active')
    expect(first.querySelector('.dot-ok')).not.toBeNull()
  })

  it('3 firms: 3 rows and no "more" line', () => {
    renderPanel([firm(3), firm(1), firm(2)])
    expect(within(screen.getByRole('list')).getAllByRole('listitem')).toHaveLength(3)
    expect(screen.queryByText(/more$/)).toBeNull()
  })

  it('rows on screen are sorted by name', () => {
    renderPanel([firm(1, { name: 'Zeta Advice' }), firm(2, { name: 'alpha Wealth' }), firm(3, { name: 'Beta Planning' })])
    const names = within(screen.getByRole('list'))
      .getAllByRole('link')
      .map((a) => a.textContent)
    expect(names).toEqual(['alpha Wealth', 'Beta Planning', 'Zeta Advice'])
  })

  it('25 firms: the 20 rows shown are the first 20 by name', () => {
    renderPanel(FIRMS)
    const names = within(screen.getByRole('list'))
      .getAllByRole('link')
      .map((a) => a.textContent)
    expect(names).toEqual(Array.from({ length: 20 }, (_, i) => `Firm ${String(i + 1).padStart(2, '0')} Ltd`))
  })

  it('20 or fewer: no "more" line', () => {
    renderPanel(FIRMS.slice(0, 20))
    expect(screen.queryByText(/more$/)).toBeNull()
  })

  it('has a Zoom in button; a close button only when pinned', () => {
    const onZoom = vi.fn()
    const onClose = vi.fn()
    const { rerender } = renderPanel(FIRMS, { onZoom, onClose })
    expect(screen.queryByRole('button', { name: 'Close list' })).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Zoom in' }))
    expect(onZoom).toHaveBeenCalledOnce()
    rerender(
      <FirmPanel title="25 firms here" firms={FIRMS} pinned onClose={onClose} onZoom={onZoom} onPointerEnter={noop} onPointerLeave={noop} />,
    )
    // Pinned: no hint line, just the labelled × (Escape works too, see below).
    expect(screen.queryByText(/Pinned|Esc or/)).toBeNull()
    expect(screen.queryByText('Click the cluster to keep this list open.')).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Close list' }))
    expect(onClose).toHaveBeenCalledOnce()
  })

  it('shows a hint when nothing is hovered', () => {
    render(<FirmPanel title={null} firms={[]} pinned={false} onClose={noop} onPointerEnter={noop} onPointerLeave={noop} />)
    expect(screen.getByText(/Hover a numbered cluster/)).toBeInTheDocument()
  })
})

describe('hover panel state', () => {
  beforeEach(() => vi.useFakeTimers())
  afterEach(() => vi.useRealTimers())

  it('opens after a pause; repeated hovers do not restart the wait', () => {
    const { result } = renderHook(() => useHoverPanel<string>())
    act(() => result.current.hover('a', 'a'))
    act(() => vi.advanceTimersByTime(OPEN_DELAY_MS - 20))
    act(() => result.current.hover('a', 'a'))
    act(() => vi.advanceTimersByTime(20))
    expect(result.current.content).toBe('a')
  })

  it('a quick sweep across clusters shows only where the pointer rests', () => {
    const { result } = renderHook(() => useHoverPanel<string>())
    for (const k of ['a', 'b', 'c']) {
      act(() => result.current.hover(k, k))
      act(() => vi.advanceTimersByTime(OPEN_DELAY_MS / 3))
    }
    expect(result.current.content).toBeNull()
    act(() => vi.advanceTimersByTime(OPEN_DELAY_MS))
    expect(result.current.content).toBe('c')
  })

  it('sticky: leaving a firm or cluster keeps it until another is hovered', () => {
    const { result } = renderHook(() => useHoverPanel<string>())
    act(() => result.current.hover('a', 'a'))
    act(() => vi.advanceTimersByTime(OPEN_DELAY_MS))
    act(() => result.current.leave())
    act(() => vi.advanceTimersByTime(60_000))
    expect(result.current.content).toBe('a')
    // Passing over another firm on the way out (no pause) doesn't change it.
    act(() => result.current.hover('b', 'b'))
    act(() => vi.advanceTimersByTime(OPEN_DELAY_MS / 2))
    act(() => result.current.leave())
    act(() => vi.advanceTimersByTime(OPEN_DELAY_MS * 2))
    expect(result.current.content).toBe('a')
    // Resting on another one does.
    act(() => result.current.hover('c', 'c'))
    act(() => vi.advanceTimersByTime(OPEN_DELAY_MS))
    expect(result.current.content).toBe('c')
  })

  it('unpinned: Escape or close (a click elsewhere) closes it', () => {
    const { result } = renderHook(() => useHoverPanel<string>())
    act(() => result.current.hover('a', 'a'))
    act(() => vi.advanceTimersByTime(OPEN_DELAY_MS))
    act(() => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    })
    expect(result.current.content).toBeNull()
    act(() => result.current.hover('b', 'b'))
    act(() => vi.advanceTimersByTime(OPEN_DELAY_MS))
    act(() => result.current.close())
    expect(result.current.content).toBeNull()
  })

  it('pinned: hovers and leaving are ignored until Escape', () => {
    const { result } = renderHook(() => useHoverPanel<string>())
    act(() => result.current.pin('a', 'a'))
    act(() => result.current.hover('b', 'b'))
    act(() => result.current.leave())
    act(() => vi.advanceTimersByTime(1000))
    expect([result.current.content, result.current.pinned]).toEqual(['a', true])
    act(() => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    })
    expect([result.current.content, result.current.pinned]).toEqual([null, false])
  })
})

describe('size on hover', () => {
  it('shows each firm’s size line from the map data, muted when awaiting', () => {
    renderPanel([
      firm(1, { size: '6 advisers (unconfirmed)', size_value: 6 }),
      firm(2, { size: '801 member firms (~4,321 advisers across members)', size_value: 801 }),
      firm(3, { size: 'Advisers: awaiting FCA Register', size_value: null }),
    ])
    expect(screen.getByText('6 advisers (unconfirmed)')).not.toHaveClass('muted')
    expect(screen.getByText('801 member firms (~4,321 advisers across members)')).toBeInTheDocument()
    expect(screen.getByText('Advisers: awaiting FCA Register')).toHaveClass('muted')
  })

  it('an older server without size shows status alone, with no separator', () => {
    const { container } = renderPanel([firm(1)])
    expect(container.querySelector('.firm-panel-size')).toBeNull()
    expect(container.querySelector('.firm-panel-status')?.textContent).toBe('Active')
  })
})

describe('row layout (the Glasgow cluster bug: status and size drawn on top of each other)', () => {
  // Read from disk: Vitest serves CSS imports (even ?raw) as empty strings.
  const css = readFileSync(`${process.cwd()}/src/index.css`, 'utf8').replace(/\/\*[\s\S]*?\*\//g, '')

  it('three stacked lines: name, location · type, then status · size as separate elements', () => {
    const { container } = renderPanel([firm(1, { town: 'Glasgow', size: '4 advisers (unconfirmed)', size_value: 4 })])
    const li = container.querySelector('.firm-panel-list li') as HTMLElement
    const lines = [...li.children]
    expect(lines.map((el) => el.className)).toEqual(['firm-panel-name', 'firm-panel-meta', 'firm-panel-status'])
    expect(lines.map((el) => el.textContent)).toEqual(['Firm 01 Ltd', 'Glasgow · Directly authorised', 'Active · 4 advisers (unconfirmed)'])
    // Status and size are two different elements, one after the other on the same line.
    const status = lines[2].querySelector('.dot-text') as HTMLElement
    const size = lines[2].querySelector('.firm-panel-size') as HTMLElement
    expect(status).toHaveTextContent('Active')
    expect(size).toHaveTextContent('4 advisers (unconfirmed)')
    expect(status).not.toContainElement(size)
    expect(size).not.toContainElement(status)
    expect(status.compareDocumentPosition(size) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
  })

  it('the CSS stacks the lines in normal flow: no grid cells to share, no absolute positioning, no clipping', () => {
    const rules = [...css.matchAll(/([^{}]*\.firm-panel[^{}]*)\{([^}]*)\}/g)].map((m) => [m[1].trim(), m[2]])
    expect(rules.length).toBeGreaterThan(0)
    for (const [selector, body] of rules) {
      expect(body, selector).not.toMatch(/grid-(row|column|area)|position:\s*absolute/)
      if (/firm-panel-(name|meta|status|size)/.test(selector)) {
        expect(body, selector).not.toMatch(/white-space:\s*nowrap|text-overflow|overflow:\s*hidden/)
      }
    }
    const li = rules.find(([sel]) => sel === '.firm-panel-list li')?.[1] ?? ''
    expect(li).toMatch(/flex-direction:\s*column/)
  })
})

describe('Obsidian status in the panel', () => {
  it('names customers, firms signing up and former customers on the status line', () => {
    renderPanel([firm(1, { obsidian: 'customer' }), firm(2, { obsidian: 'signing_up' }), firm(3, { obsidian: 'former' }), firm(4, { obsidian: null })])
    const lines = screen.getAllByRole('listitem').map((li) => li.querySelector('.firm-panel-status')!.textContent)
    expect(lines[0]).toContain('Obsidian customer')
    expect(lines[1]).toContain('Signing up')
    expect(lines[2]).toContain('Former customer')
    expect(lines[3]).not.toMatch(/Obsidian|Signing|Former/)
  })
})
