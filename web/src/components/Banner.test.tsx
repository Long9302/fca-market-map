import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { Banner } from './Banner'

function draw(isDemo: boolean) {
  vi.stubGlobal('fetch', vi.fn(async () => new Response(JSON.stringify({ is_demo: isDemo, firms_with_advisers_counted: 0 }))))
  render(
    <QueryClientProvider client={new QueryClient()}>
      <Banner />
    </QueryClientProvider>,
  )
}

afterEach(() => vi.unstubAllGlobals())

describe('data banner', () => {
  it('says the demo is invented when the API says is_demo', async () => {
    draw(true)
    expect(await screen.findByText('Demo data: invented firms and people.')).toBeInTheDocument()
    expect(screen.queryByText(/internal GTM seed/)).toBeNull()
  })

  it('shows the seed notice on the real database', async () => {
    draw(false)
    expect(await screen.findByText(/Data: internal GTM seed/)).toBeInTheDocument()
    expect(screen.queryByText(/Demo data/)).toBeNull()
  })
})
