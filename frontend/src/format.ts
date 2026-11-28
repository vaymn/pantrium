import type { Slot } from './api'

export const SLOTS: [Slot, string][] = [
  ['breakfast', 'Petit-déjeuner'],
  ['lunch', 'Déjeuner'],
  ['snack', 'Collation'],
  ['dinner', 'Dîner'],
]

export const iso = (d: Date) => new Date(d.getTime() - d.getTimezoneOffset() * 60000).toISOString().slice(0, 10)
export const parse = (s: string) => { const [y, m, d] = s.split('-').map(Number); return new Date(y, m - 1, d) }
export const addDays = (s: string, n: number) => { const d = parse(s); d.setDate(d.getDate() + n); return iso(d) }
export const today = () => iso(new Date())

export const r0 = (n: number) => Math.round(n || 0)
export const r1 = (n: number) => Math.round((n || 0) * 10) / 10
export const fmt = (n: number) => r0(n).toLocaleString('fr-FR')

/** Slot matching the current time of day (same thresholds as the original artifact). */
export function slotNow(): Slot {
  const d = new Date()
  const h = d.getHours() + d.getMinutes() / 60
  return h < 10.5 ? 'breakfast' : h < 15 ? 'lunch' : h < 18.5 ? 'snack' : 'dinner'
}

export const fmtPortions = (n: number) => (Math.round(n * 2) / 2).toLocaleString('fr-FR')

/** A scaled ingredient quantity for display: grams to the unit, and pieces (to the half) when the
 *  ingredient is counted in pieces. */
export function fmtQty(grams: number, pieceG?: number | null): string {
  // Non-breaking spaces: a quantity never wraps inside itself.
  const g = `${r0(grams).toLocaleString('fr-FR')}\u00a0g`
  if (!pieceG) return g
  const p = Math.round((grams / pieceG) * 2) / 2
  return p > 0 ? `${fmtPortions(p)}\u00a0pièce${p > 1 ? 's' : ''}\u00a0(${g})` : g
}
