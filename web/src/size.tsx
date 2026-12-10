// Firm size by firm type, as the API sends it (`size`): a network by its
// member firms (with advisers across members when counted), any other firm
// by its advisers, labelled "unconfirmed" while the count comes from
// workplace location. Older servers send no `size`: built from `advisers`.

import type { Size } from './api/types'
import { fmt } from './text'

export const AWAITING = 'Advisers: awaiting FCA Register'

const plural = (n: number, one: string, many: string) => `${fmt(n)} ${n === 1 ? one : many}`

/** The size from the API, or one built from an adviser count. */
export function sizeOf(size: Size | null | undefined, advisers: number | null = null): Size {
  if (size) return size
  return {
    kind: 'firm',
    advisers,
    source: null,
    source_label: null,
    text: advisers === null ? AWAITING : plural(advisers, 'adviser', 'advisers'),
  }
}

/** Main text, a smaller secondary line, and whether it is a real count. */
export function sizeParts(s: Size): { main: string; secondary: string | null; known: boolean } {
  if (s.kind === 'network') {
    return {
      main: plural(s.members, 'member firm', 'member firms'),
      secondary: s.member_advisers ? `~${plural(s.member_advisers, 'adviser', 'advisers')} across members` : null,
      known: true,
    }
  }
  if (s.advisers === null) return { main: AWAITING, secondary: null, known: false }
  return { main: plural(s.advisers, 'adviser', 'advisers'), secondary: s.source_label, known: true }
}

/** One line: "12 member firms (~340 advisers across members)". */
export function sizeLine(s: Size): string {
  const { main, secondary } = sizeParts(s)
  return secondary ? `${main} (${secondary})` : main
}

/** Size as main text with its secondary line smaller (`inline`: on the
 *  same line, in brackets). `noSource`: a firm's count without its source
 *  ("unconfirmed"), where a column heading explains it once. */
export function SizeValue({ size, inline = false, noSource = false }: { size: Size; inline?: boolean; noSource?: boolean }) {
  const parts = sizeParts(size)
  const { main, known } = parts
  const secondary = noSource && size.kind !== 'network' ? null : parts.secondary
  return (
    <span className="size-value">
      <span className={known ? undefined : 'muted'}>{main}</span>
      {secondary &&
        (inline ? (
          <span className="muted small"> ({secondary})</span>
        ) : (
          <span className="muted small size-secondary">{secondary}</span>
        ))}
    </span>
  )
}
