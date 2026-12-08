// The list view's last query string, so the firm page can link back to it.
let last = ''
export const rememberListSearch = (search: string) => {
  last = search
}
export const lastListSearch = () => last
