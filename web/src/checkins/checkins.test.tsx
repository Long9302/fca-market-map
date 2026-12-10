import { fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { CheckIn, CheckInsResponse } from '../api/types'
import template from '../templates/feedback-email.txt?raw'
import { prospectsTabOf, withProspectsTab } from '../overview/prospectsPage'
import { CheckIns, FeedbackEmail, whenText } from './CheckIns'
import { emailText, feedbackEmail, fill, mailtoHref, parseTemplate } from './email'

const HARBOUR = { firm_name: 'Harbour IFA', signed_up: '2025-12-18', active_advisers: 4 }

const item = (over: Partial<CheckIn> = {}): CheckIn => ({
  frn: '123456',
  name: 'Harbour IFA',
  status: 'CUSTOMER',
  first_signed_up: '2025-12-18',
  months: 11,
  anniversary: '2026-12-18',
  years: 1,
  days_until: 8,
  active_advisers: 4,
  register_advisers: 12,
  adoption: '4 of 12 advisers',
  ...over,
})

const response = (items: CheckIn[]): CheckInsResponse => ({
  today: '2026-12-10',
  window_days: 30,
  customers_known: true,
  count: items.length,
  items,
})

afterEach(() => vi.restoreAllMocks())

describe('feedback email template', () => {
  it('reads the subject and body from the template file', () => {
    const t = parseTemplate(template)
    expect(t.subject).toBe("A year with Obsidian: how's it going, {firm_name}?")
    expect(t.body.startsWith('Hi [First name],\n\nIt\'s been a year since {firm_name}')).toBe(true)
    expect(t.body.endsWith("If you'd prefer not to receive emails like this, just let me know.")).toBe(true)
    expect(t.body).not.toContain('Body:')
  })

  it('fills in the firm, sign-up date and active advisers, leaving [brackets] for the sender', () => {
    const e = feedbackEmail(HARBOUR)
    expect(e.subject).toBe("A year with Obsidian: how's it going, Harbour IFA?")
    expect(e.body).toContain('since Harbour IFA started using Obsidian (you signed up on 18 December 2025)')
    expect(e.body).toContain('You currently have 4 advisers using Obsidian.')
    expect(e.body).toContain('[survey link]')
    expect(e.body).toContain('[Your name]')
    expect(e.body).not.toMatch(/\{(firm_name|signed_up|active_advisers)\}/)
  })

  it('keeps unknown placeholders and copes with Windows line ends', () => {
    const e = fill(parseTemplate('Subject: Hi {firm_name}\r\nBody:\r\nLine {nope}\r\n'), HARBOUR)
    expect(e).toEqual({ subject: 'Hi Harbour IFA', body: 'Line {nope}' })
  })
})

describe('mailto link', () => {
  it('has no recipient and encodes subject and body exactly', () => {
    const e = feedbackEmail({ ...HARBOUR, firm_name: 'Smith & Jones? Ltd #1' })
    const href = mailtoHref(e)
    expect(href.startsWith('mailto:?subject=')).toBe(true)
    // One subject and one body parameter: '&', '?' and '#' in the name are encoded.
    const query = href.slice('mailto:?'.length)
    expect(query.split('&').map((kv) => kv.split('=')[0])).toEqual(['subject', 'body'])
    expect(href).not.toMatch(/[#\s]/)
    expect(href).toContain('%26%20Jones%3F%20Ltd%20%231')
    // Line breaks as CRLF; bullets and apostrophes survive.
    expect(href).toContain('%0D%0A%0D%0AIt\'s%20been')
    const params = new URLSearchParams(query.replace(/\+/g, '%2B'))
    expect(params.get('subject')).toBe(e.subject)
    expect(params.get('body')).toBe(e.body.replace(/\n/g, '\r\n'))
    expect(params.get('body')).toContain('• What')
  })

  it('copies the same text as the draft', () => {
    const e = feedbackEmail(HARBOUR)
    expect(emailText(e)).toBe(`Subject: ${e.subject}\n\n${e.body}\n`)
  })
})

describe('Check-ins tab', () => {
  it('lists due customers with a firm link, dates, months and adoption', () => {
    render(<CheckIns data={response([item(), item({ frn: '2', name: 'Older Ltd', days_until: -10, anniversary: '2026-11-30', register_advisers: null, adoption: '2 advisers' })])} />)
    const rows = within(screen.getByRole('table', { name: 'Check-ins' })).getAllByRole('row').slice(1)
    expect(rows).toHaveLength(2)
    const first = rows[0]
    expect(within(first).getByRole('link', { name: 'Harbour IFA' })).toHaveAttribute('href', '/firm/123456')
    expect(first).toHaveTextContent('18 December 2025')
    expect(first).toHaveTextContent('18 December 2026 (1 year, in 8 days)')
    expect(first).toHaveTextContent('4 of 12 advisers')
    expect(rows[1]).toHaveTextContent('10 days ago')
    expect(rows[1]).toHaveTextContent('2 advisers')
  })

  it('drafts in the email app only when clicked, and never sends', () => {
    const open = vi.spyOn(window, 'open').mockImplementation(() => null)
    const fetchSpy = vi.spyOn(globalThis, 'fetch')
    render(<CheckIns data={response([item()])} />)
    const draft = screen.getByRole('link', { name: 'Draft feedback email to Harbour IFA' })
    expect(draft.getAttribute('href')).toBe(mailtoHref(feedbackEmail(HARBOUR)))
    expect(draft.getAttribute('href')).toMatch(/^mailto:\?/)
    expect(draft).not.toHaveAttribute('target')
    // Rendering and copying open nothing and send nothing.
    fireEvent.click(screen.getByRole('button', { name: 'Copy feedback email for Harbour IFA' }))
    expect(open).not.toHaveBeenCalled()
    expect(fetchSpy).not.toHaveBeenCalled()
  })

  it('copies the email', async () => {
    const write = vi.fn().mockResolvedValue(undefined)
    Object.defineProperty(navigator, 'clipboard', { value: { writeText: write }, configurable: true })
    render(<FeedbackEmail customer={item()} />)
    fireEvent.click(screen.getByRole('button', { name: /Copy feedback email/ }))
    expect(await screen.findByText('Copied')).toBeInTheDocument()
    expect(write).toHaveBeenCalledWith(emailText(feedbackEmail(HARBOUR)))
  })

  it('has no email buttons for anyone but customers', () => {
    for (const status of ['FORMER', 'SIGNING_UP', 'NONE', 'UNKNOWN']) {
      const { container, unmount } = render(<FeedbackEmail customer={item({ status })} />)
      expect(container).toBeEmptyDOMElement()
      unmount()
    }
  })

  it('says so when nobody is due', () => {
    render(<CheckIns data={response([])} />)
    expect(screen.getByText('No customers are due a check-in with these filters.')).toBeInTheDocument()
    expect(screen.queryByRole('link', { name: /Draft feedback email/ })).toBeNull()
  })

  it('is a prospects tab in the URL', () => {
    expect(prospectsTabOf(withProspectsTab('', 'checkins'))).toBe('checkins')
    expect(whenText(0)).toBe('today')
    expect(whenText(1)).toBe('in 1 day')
    expect(whenText(-3)).toBe('3 days ago')
  })
})
