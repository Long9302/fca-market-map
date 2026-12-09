import { fmt } from '../text'

/** Staff sums rounded to the nearest 10 ("≈ 1,230"); small ones "< 10". */
export function approx(n: number): string {
  if (n > 0 && n < 5) return '< 10'
  return `≈ ${fmt(Math.round(n / 10) * 10)}`
}

/** Founding decades, with everything before 1950 in one column. */
export function decades(rows: { decade: number; count: number }[]) {
  const early = rows.filter((r) => r.decade < 1950).reduce((n, r) => n + r.count, 0)
  return [
    ...(early ? [{ key: 'early', label: 'Before 1950', value: early }] : []),
    ...rows.filter((r) => r.decade >= 1950).map((r) => ({ key: String(r.decade), label: `${r.decade}s`, value: r.count })),
  ]
}

/** 1, 2, 2.5 or 5 times a power of ten, at least `n`. */
export function niceMax(n: number): number {
  const p = 10 ** Math.floor(Math.log10(n))
  return ([1, 2, 2.5, 5, 10].map((m) => m * p).find((v) => v >= n) ?? 10 * p)
}
