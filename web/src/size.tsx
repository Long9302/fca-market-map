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

/** The compact table cell: "103 firms" with "~311 advisers" underneath
 *  for a network, "6 advisers" alone for a firm, "—" while awaiting the
 *  FCA Register; the full wording in `title`. */
export function sizeCellParts(s: Size): { main: string; secondary: string | null; title: string; known: boolean } {
  if (s.kind === 'network') {
    const across = s.member_advisers ? ` · about ${plural(s.member_advisers, 'adviser', 'advisers')} across members` : ''
    return {
      main: plural(s.members, 'firm', 'firms'),
      secondary: s.member_advisers ? `~${plural(s.member_advisers, 'adviser', 'advisers')}` : null,
      title: `${plural(s.members, 'member firm', 'member firms')}${across}`,
      known: true,
    }
  }
  if (s.advisers === null) return { main: '—', secondary: null, title: AWAITING, known: false }
  const n = plural(s.advisers, 'adviser', 'advisers')
  return { main: n, secondary: null, title: `${n} (counted from customer-facing people on the FCA Register)`, known: true }
}

export function SizeCell({ size }: { size: Size }) {
  const { main, secondary, title, known } = sizeCellParts(size)
  return (
    <span className="size-cell" title={title}>
      <span className={known ? 'size-main' : 'size-main muted'}>{main}</span>
      {secondary && <span className="size-sub muted small">{secondary}</span>}
    </span>
  )
}

/** Size as main text with its secondary line smaller (`inline`: on the
 *  same line, in brackets). */
export function SizeValue({ size, inline = false }: { size: Size; inline?: boolean }) {
  const { main, secondary, known } = sizeParts(size)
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
