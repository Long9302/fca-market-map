import { fmt } from '../text'

/** Staff sums rounded to the nearest 10 ("≈ 1,230"); small ones "< 10". */
export function approx(n: number): string {
  if (n > 0 && n < 5) return '< 10'
  return `≈ ${fmt(Math.round(n / 10) * 10)}`
}
