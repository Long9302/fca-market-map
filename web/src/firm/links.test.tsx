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
  it('shows only the firm name and ↗, linking to the homepage', () => {
    renderWebsite(WEBSITE)
    const dd = valueOf('Website')
    const link = within(dd).getByRole('link')
    expect(link).toHaveTextContent(`${NAME} ↗`)
    expect(link).toHaveAttribute('href', WEBSITE)
    // No web address anywhere on the page, and no grey line underneath.
    expect(dd.textContent).not.toMatch(/abvision|https?:|www\./)
    expect(dd.querySelector('.muted')).toBeNull()
  })

  it('screen readers hear "<firm> website, opens in a new tab", with the address as its description', () => {
    renderWebsite('https://www.isio.com/about-us/', 'Isio Group')
    const link = within(valueOf('Website')).getByRole('link')
    expect(link).toHaveAccessibleName('Isio Group website, opens in a new tab')
    expect(link).toHaveAccessibleDescription('https://www.isio.com/about-us/')
    expect(within(link).getByText('↗')).toHaveAttribute('aria-hidden', 'true')
  })

  it.each([
    ['https://www.isio.com/about-us/', 'https://www.isio.com'],
    ['www.isio.com/contact?x=1', 'https://www.isio.com'],
    ['http://example.co.uk/a/b#c', 'http://example.co.uk'],
  ])('%j links to %s; the full address is only in the tooltip', (stored, home) => {
    renderWebsite(stored)
    const dd = valueOf('Website')
    const link = within(dd).getByRole('link')
    expect(link).toHaveAttribute('href', home)
    expect(link).toHaveAttribute('title', stored)
    expect(link).toHaveTextContent(`${NAME} ↗`)
    expect(dd).not.toHaveTextContent(stored)
  })

  it('without a firm name the text is "Website"', () => {
    renderWebsite(WEBSITE, null)
    const link = within(valueOf('Website')).getByRole('link')
    expect(link).toHaveTextContent('Website ↗')
    expect(link).toHaveAccessibleName('Firm website, opens in a new tab')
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
    // Bare values link only when they start with a domain.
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
    ['www.isio.com', 'https://www.isio.com'],
    ['  www.Example.co.uk/ ', 'https://www.example.co.uk'],
    ['example.com', 'https://example.com'],
    ['brown-and-co.co.uk/', 'https://brown-and-co.co.uk'],
    ['two10investmentservices.co.uk.', 'https://two10investmentservices.co.uk'],
    ['https://www.example.co.uk./', 'https://www.example.co.uk'],
  ])('%j links to %s under the firm name', (value, href) => {
    renderWebsite(value)
    const link = within(valueOf('Website')).getByRole('link')
    expect(link).toHaveAttribute('href', href)
    expect(link).toHaveAttribute('title', value.trim())
    expect(link).toHaveAttribute('target', '_blank')
    expect(link).toHaveAttribute('rel', 'noopener noreferrer')
    expect(link).toHaveTextContent(`${NAME} ↗`)
  })
})

describe('second firm: 1 FS Limited (FRN 467720)', () => {
  const name = '1 FS Limited'
  const website = 'https://www.1fsltd.co.uk'
  const linkedin = 'https://www.linkedin.com/company/1fs-ltd'

  it('website link', () => {
    renderWebsite(website, name)
    const link = within(valueOf('Website')).getByRole('link')
    expect(link).toHaveTextContent(`${name} ↗`)
    expect(link).toHaveAttribute('href', website)
    expect(link).toHaveAttribute('target', '_blank')
    expect(link).toHaveAttribute('rel', 'noopener noreferrer')
    expect(link).toHaveAttribute('title', website)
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

  it('a trailing slash is still the homepage', () => {
    renderWebsite(`${website}/`, name)
    expect(within(valueOf('Website')).getByRole('link')).toHaveAttribute('href', website)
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
    const link = within(valueOf('Website')).getByRole('link')
    expect(link).toHaveTextContent(`${name} ↗`)
    expect(link).toHaveAttribute('href', href)
    expect(link).toHaveAttribute('title', stored)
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
    expect(link).toHaveTextContent(`${name} ↗`)
    expect(link).toHaveAccessibleName(`${name} website, opens in a new tab`)
    expect(link.innerHTML).not.toMatch(/&amp;amp;|&#39;/)
  })

  it('LinkedIn link shows the name as written', () => {
    renderLinkedIn(LINKEDIN, name)
    const link = within(valueOf('LinkedIn')).getByRole('link')
    expect(link.firstChild?.textContent).toBe(`${name} on LinkedIn`)
    expect(link.textContent).not.toContain('&amp;')
  })
})

describe('no broken-link reporting', () => {
  it('the website row has the link and nothing else', () => {
    renderWebsite(WEBSITE)
    const dd = valueOf('Website')
    expect(within(dd).queryByRole('button')).toBeNull()
    expect(dd).not.toHaveTextContent(/report/i)
    expect(within(dd).getAllByRole('link')).toHaveLength(1)
  })
})
