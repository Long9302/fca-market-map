import { fireEvent, render, screen } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import { Sidebar } from './Sidebar'

const renderSidebar = (collapsed: boolean, onToggle = () => {}) =>
  render(<Sidebar current="list" search="" collapsed={collapsed} onToggle={onToggle} />)

describe('sidebar toggle', () => {
  it('open: "Collapse sidebar" with the panel-left-close icon', () => {
    const onToggle = vi.fn()
    renderSidebar(false, onToggle)
    const button = screen.getByRole('button', { name: 'Collapse sidebar' })
    expect(button).toHaveAttribute('title', 'Collapse sidebar')
    expect(button).toHaveAttribute('aria-expanded', 'true')
    const icon = button.querySelector('svg')
    expect(icon).toHaveClass('lucide-panel-left-close')
    expect(icon).toHaveAttribute('aria-hidden', 'true')
    expect(icon).toHaveAttribute('width', '18')
    expect(button).not.toHaveTextContent('«')
    fireEvent.click(button)
    expect(onToggle).toHaveBeenCalledOnce()
  })

  it('collapsed: "Expand sidebar" with the panel-left-open icon', () => {
    renderSidebar(true)
    const button = screen.getByRole('button', { name: 'Expand sidebar' })
    expect(button).toHaveAttribute('title', 'Expand sidebar')
    expect(button).toHaveAttribute('aria-expanded', 'false')
    expect(button.querySelector('svg')).toHaveClass('lucide-panel-left-open')
    expect(button).not.toHaveTextContent('»')
  })
})
