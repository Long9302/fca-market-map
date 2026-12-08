interface Props {
  page: number
  pageCount: number
  pageSize: number
  total: number
  onPage: (page: number) => void
}

/** "1–50 of 4,138" with first/previous/next/last buttons. */
export function Pager({ page, pageCount, pageSize, total, onPage }: Props) {
  const from = total === 0 ? 0 : (page - 1) * pageSize + 1
  const to = Math.min(page * pageSize, total)
  const fmt = (n: number) => n.toLocaleString('en-GB')
  const atStart = page <= 1
  const atEnd = page >= pageCount
  const button = (label: string, text: string, target: number, disabled: boolean) => (
    <button type="button" className="pager-button" aria-label={label} disabled={disabled} onClick={() => onPage(target)}>
      {text}
    </button>
  )
  return (
    <nav className="pager" aria-label="Result pages">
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
