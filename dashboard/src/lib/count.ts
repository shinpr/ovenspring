// Whole-number settings as the owner types them.

/** The largest number the server's whole-number settings hold (they are 32-bit unsigned). */
const MAX_COUNT = 4294967295
export const WHOLE_NUMBER = `Enter a whole number from 1 to ${MAX_COUNT}.`

export function count(text: string, optional: boolean): number | null | 'invalid' {
  const entered = text.trim()
  if (entered === '' && optional) {
    return null
  }
  // Checked as text: Number() rounds a long fraction such as 2.0000000000000001 to a whole number.
  if (!/^\d+$/.test(entered)) {
    return 'invalid'
  }
  const n = Number(entered)
  return n <= MAX_COUNT ? n : 'invalid'
}
