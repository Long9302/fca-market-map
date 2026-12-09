// Display text shared across the app.

/** "RETIREMENT_PLANNING" → "Retirement planning". */
export function serviceLabel(code: string): string {
  const words = code.replaceAll('_', ' ').trim().toLowerCase()
  return words.charAt(0).toUpperCase() + words.slice(1)
}

/** Whole number in en-GB style: 4,138. */
export const fmt = (n: number) => n.toLocaleString('en-GB')
