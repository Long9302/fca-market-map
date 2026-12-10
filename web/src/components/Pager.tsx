interface Props {
  page: number
  pageCount: number
  pageSize: number
  total: number
  onPage: (page: number) => void
  /** What is paged, for the labels: "prospects" gives "Next page of
   *  prospects" and a "Prospects pages" landmark. Default: results. */
  what?: string
}

/** "1–50 of 4,138" with first/previous/next/last buttons. */
export function Pager({ page, pageCount, pageSize, total, onPage, what }: Props) {
  const from = total === 0 ? 0 : (page - 1) * pageSize + 1
  const to = Math.min(page * pageSize, total)
  const fmt = (n: number) => n.toLocaleString('en-GB')
  const atStart = page <= 1
  const atEnd = page >= pageCount
  const button = (label: string, text: string, target: number, disabled: boolean) => (
    <button
      type="button"
      className="pager-button"
      aria-label={what ? `${label} of ${what}` : label}
      title={what ? `${label} of ${what}` : label}
      disabled={disabled}
      onClick={() => onPage(target)}
    >
      {text}
    </button>
  )
  return (
    <nav className="pager" aria-label={what ? `${what.charAt(0).toUpperCase()}${what.slice(1)} pages` : 'Result pages'}>
      <span className="pager-range" aria-live="polite">
        {fmt(from)}–{fmt(to)} of {fmt(total)}
      </span>
      {pageCount > 1 && (
        <span className="pager-buttons">
          {button('First page', '«', 1, atStart)}
          {button('Previous page', '‹', page - 1, atStart)}
          <span className="pager-page">
            Page {fmt(page)} of {fmt(pageCount)}
          </span>
          {button('Next page', '›', page + 1, atEnd)}
          {button('Last page', '»', pageCount, atEnd)}
        </span>
      )}
    </nav>
  )
}
