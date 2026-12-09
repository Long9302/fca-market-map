import { render, screen, within } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import type { Contact, SeedEstimates } from '../api/types'
import { ContactSection } from './ContactSection'
import { SeedEstimatesSection } from './SeedEstimatesSection'

const NAME = 'AB Vision Financial Ltd'
const WEBSITE = 'https://www.abvision.co.uk'
const LINKEDIN = 'https://www.linkedin.com/company/abvision-inc'

function contact(website: string | null): Contact {
  return {
    address_type: null,
    address_lines: null,
    town: null,
    postcode: null,
    phone: null,
    email: null,
    website,
    contact_name: null,
  }
}

function seed(linkedin: string | null): SeedEstimates {
  return {
    linkedin,
    year_founded: null,
    employee_count_estimate: null,
    seed_latitude: null,
    seed_longitude: null,
    note: 'Seed note.',
  }
}

/** The <dd> next to the <dt> with this label. */
function valueOf(label: string): HTMLElement {
  const dd = screen.getByText(label, { selector: 'dt' }).nextElementSibling
  if (!(dd instanceof HTMLElement)) throw new Error(`no value for ${label}`)
  return dd
}

const renderWebsite = (website: string | null, name: string | null = NAME) =>
  render(<ContactSection contacts={[contact(website)]} firmName={name} />)

const renderLinkedIn = (linkedin: string | null, name: string | null = NAME) =>
  render(<SeedEstimatesSection seed={seed(linkedin)} firmName={name} />)

describe('website link', () => {
  it('is named after the firm and shows the domain underneath', () => {
    renderWebsite(WEBSITE)
    const link = within(valueOf('Website')).getByRole('link')
    // The ↗ is decorative, so screen readers hear the name and the new-tab hint.
    expect(link).toHaveAccessibleName(`${NAME} (opens in a new tab)`)
    expect(link.firstChild?.textContent).toBe(NAME)
    expect(link).toHaveAttribute('href', WEBSITE)
    const sub = within(valueOf('Website')).getByText('abvision.co.uk')
    expect(sub).toHaveClass('muted', 'small')
    expect(link).not.toContainElement(sub)
  })
})

describe('LinkedIn link', () => {
  it('reads "<firm> on LinkedIn" and shows the short page name underneath', () => {
    renderLinkedIn(LINKEDIN)
    const link = within(valueOf('LinkedIn')).getByRole('link')
    expect(link.firstChild?.textContent).toBe(`${NAME} on LinkedIn`)
    expect(link).toHaveAttribute('href', LINKEDIN)
    const sub = within(valueOf('LinkedIn')).getByText('linkedin.com/company/abvision-inc')
    expect(sub).toHaveClass('muted', 'small')
  })

  it('carries the seed caveat about name matching', () => {
    renderLinkedIn(LINKEDIN)
    expect(
      screen.getByText(
        'Website and LinkedIn were matched by name in the seed and may belong to a different company.',
      ),
    ).toBeInTheDocument()
  })
})

describe('both links', () => {
  it.each([
    ['Website', () => renderWebsite(WEBSITE), WEBSITE],
    ['LinkedIn', () => renderLinkedIn(LINKEDIN), LINKEDIN],
  ])('%s opens in a new tab safely, with the full URL on hover', (label, draw, url) => {
    draw()
    const link = within(valueOf(label)).getByRole('link')
    expect(link).toHaveAttribute('target', '_blank')
    expect(link).toHaveAttribute('rel', 'noopener noreferrer')
    expect(link).toHaveAttribute('title', url)
    expect(within(link).getByText('↗')).toHaveAttribute('aria-hidden', 'true')
  })
})

describe('values that are not links are plain text', () => {
  const bad = [
    'javascript:alert(1)',
    'ftp://example.com',
    // Bare values link only when they are a plain domain.
    'www.example.com/about',
    'www.example.com?x=1',
    'www.exa mple.com',
    'www.example',
    'example',
    'example.c0m',
    '-example.com',
    'example.com:8080',
    'user@example.com',
    '//example.com',
    'javascript:www.example.com',
    'javascript:example.com',
  ]

  it.each(bad)('website %s', (value) => {
    renderWebsite(value)
    const dd = valueOf('Website')
    expect(within(dd).queryByRole('link')).toBeNull()
    expect(dd.querySelector('a')).toBeNull()
    expect(dd).toHaveTextContent(value)
  })

  it.each([...bad, 'www.example.com', 'example.com', 'linkedin.com/company/abvision-inc'])('LinkedIn %s', (value) => {
    renderLinkedIn(value)
    const dd = valueOf('LinkedIn')
    expect(dd.querySelector('a')).toBeNull()
    expect(dd).toHaveTextContent(value)
  })

  it('LinkedIn URL on another site', () => {
    renderLinkedIn('https://example.com/company/abvision-inc')
    expect(valueOf('LinkedIn').querySelector('a')).toBeNull()
  })
})

describe('bare-domain websites', () => {
  it.each([
    ['www.example.com', 'https://www.example.com', 'example.com'],
    ['  www.Example.co.uk/ ', 'https://www.Example.co.uk/', 'example.co.uk'],
    ['example.com', 'https://example.com', 'example.com'],
    ['brown-and-co.co.uk/', 'https://brown-and-co.co.uk/', 'brown-and-co.co.uk'],
  ])('%j links to https:// + the value', (value, href, domain) => {
    renderWebsite(value)
    const dd = valueOf('Website')
    const link = within(dd).getByRole('link')
    expect(link).toHaveAttribute('href', href)
    expect(link).toHaveAttribute('title', href)
    expect(link).toHaveAttribute('target', '_blank')
    expect(link).toHaveAttribute('rel', 'noopener noreferrer')
    expect(link.firstChild?.textContent).toBe(NAME)
    expect(within(dd).getByText(domain)).toHaveClass('muted', 'small')
  })
})

describe('second firm: 1 FS Limited (FRN 467720)', () => {
  const name = '1 FS Limited'
  const website = 'https://www.1fsltd.co.uk'
  const linkedin = 'https://www.linkedin.com/company/1fs-ltd'

  it('website link', () => {
    renderWebsite(website, name)
    const dd = valueOf('Website')
    const link = within(dd).getByRole('link')
    expect(link.firstChild?.textContent).toBe(name)
    expect(link).toHaveAttribute('href', website)
    expect(link).toHaveAttribute('target', '_blank')
    expect(link).toHaveAttribute('rel', 'noopener noreferrer')
    expect(link).toHaveAttribute('title', website)
    expect(within(dd).getByText('1fsltd.co.uk')).toHaveClass('muted', 'small')
  })

  it('LinkedIn link', () => {
    renderLinkedIn(linkedin, name)
    const dd = valueOf('LinkedIn')
    const link = within(dd).getByRole('link')
    expect(link.firstChild?.textContent).toBe(`${name} on LinkedIn`)
    expect(link).toHaveAttribute('href', linkedin)
    expect(link).toHaveAttribute('target', '_blank')
    expect(link).toHaveAttribute('rel', 'noopener noreferrer')
    expect(link).toHaveAttribute('title', linkedin)
    expect(within(dd).getByText('linkedin.com/company/1fs-ltd')).toHaveClass('muted', 'small')
  })

  it('a trailing slash shows the same muted text', () => {
    renderWebsite(`${website}/`, name)
    const dd = valueOf('Website')
    expect(within(dd).getByRole('link')).toHaveAttribute('href', `${website}/`)
    expect(within(dd).getByText('1fsltd.co.uk')).toHaveClass('muted', 'small')
  })

  it('a trailing slash on LinkedIn shows the same muted text', () => {
    renderLinkedIn(`${linkedin}/`, name)
    expect(within(valueOf('LinkedIn')).getByText('linkedin.com/company/1fs-ltd')).toBeInTheDocument()
  })

  it.each([
    ['www.1fsltd.co.uk', 'https://www.1fsltd.co.uk'],
    ['1fsltd.co.uk', 'https://1fsltd.co.uk'],
  ])('website stored as %j links to %s', (stored, href) => {
    renderWebsite(stored, name)
    const dd = valueOf('Website')
    const link = within(dd).getByRole('link')
    expect(link.firstChild?.textContent).toBe(name)
    expect(link).toHaveAttribute('href', href)
    expect(link).toHaveAttribute('title', href)
    expect(link).toHaveAttribute('target', '_blank')
    expect(link).toHaveAttribute('rel', 'noopener noreferrer')
    expect(within(dd).getByText('1fsltd.co.uk')).toHaveClass('muted', 'small')
  })
})

describe('missing values', () => {
  it.each([null, '', '   '])('website %j shows "Not known" (a seed value) and no link', (value) => {
    renderWebsite(value)
    const dd = valueOf('Website')
    expect(dd).toHaveTextContent(/^Not known$/)
    expect(dd.querySelector('a')).toBeNull()
  })

  it.each([null, '', '   '])('LinkedIn %j shows "Not known" (a seed value) and no link', (value) => {
    renderLinkedIn(value)
    const dd = valueOf('LinkedIn')
    expect(dd).toHaveTextContent(/^Not known$/)
    expect(dd.querySelector('a')).toBeNull()
  })
})

describe('names with & and apostrophes', () => {
  const name = "Brown & Co's Wealth"

  it('website link shows the name as written', () => {
    renderWebsite(WEBSITE, name)
    const link = within(valueOf('Website')).getByRole('link')
    expect(link.firstChild?.textContent).toBe(name)
    expect(link.innerHTML).not.toMatch(/&amp;amp;|&amp;#39;|&#39;/)
  })

  it('LinkedIn link shows the name as written', () => {
    renderLinkedIn(LINKEDIN, name)
    const link = within(valueOf('LinkedIn')).getByRole('link')
    expect(link.firstChild?.textContent).toBe(`${name} on LinkedIn`)
    expect(link.textContent).not.toContain('&amp;')
  })
})
