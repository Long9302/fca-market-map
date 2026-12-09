import { Link } from '../components/Link'

export function NotFound({ what = 'There is no page at this address.', backHref = '/' }: {
  what?: string
  backHref?: string
}) {
  return (
    <main className="page not-found">
      <p className="not-found-code">404</p>
      <h1>Not found</h1>
      <p className="muted">{what}</p>
      <Link href={backHref}>← Back to search</Link>
    </main>
  )
}
