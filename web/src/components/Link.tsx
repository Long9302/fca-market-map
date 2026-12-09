import type { AnchorHTMLAttributes, MouseEvent } from 'react'
import { navigate } from '../router'

type Props = AnchorHTMLAttributes<HTMLAnchorElement> & {
  href: string
  /** History state for the new entry (see navigate), or a function making
   *  it at click time. */
  state?: unknown
}

/** An <a> that navigates in-app on a plain left click. */
export function Link({ href, state, onClick, ...rest }: Props) {
  const handle = (e: MouseEvent<HTMLAnchorElement>) => {
    onClick?.(e)
    if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return
    e.preventDefault()
    navigate(href, { state: typeof state === 'function' ? (state as () => unknown)() : state })
  }
  return <a href={href} onClick={handle} {...rest} />
}
