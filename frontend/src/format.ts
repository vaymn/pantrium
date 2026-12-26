import type { Slot, Unit } from './api'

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
/** Long French date, e.g. "3 mars 2025". */
export const longDate = (s: string) => parse(s).toLocaleDateString('fr-FR', { day: 'numeric', month: 'long', year: 'numeric' })

export const r0 = (n: number) => Math.round(n || 0)
export const r1 = (n: number) => Math.round((n || 0) * 10) / 10
/** Display: whole number with French digit grouping ("1 757"). */
export const fmt = (n: number) => r0(n).toLocaleString('fr-FR')
/** Display: one decimal with a French decimal comma ("18,6"). */
export const fmt1 = (n: number) => r1(n).toLocaleString('fr-FR')

/** Slot matching the current time of day (same thresholds as the original artifact). */
export function slotNow(): Slot {
  const d = new Date()
  const h = d.getHours() + d.getMinutes() / 60
  return h < 10.5 ? 'breakfast' : h < 15 ? 'lunch' : h < 18.5 ? 'snack' : 'dinner'
}

export const fmtPortions = (n: number) => (Math.round(n * 2) / 2).toLocaleString('fr-FR')

/** A quantity in an ingredient's unit, for display: grams to the unit, pieces to the half (below
 *  half a piece, to the tenth). Non-breaking spaces: it never wraps inside itself. */
export function fmtQty(q: number, unit: Unit): string {
  if (unit === 'g') return `${r0(q).toLocaleString('fr-FR')}\u00a0g`
  // To the half from half a piece; below, to the tenth (at least 0.1, never "0 pièce").
  const p = q >= 0.5 ? Math.round(q * 2) / 2 : Math.max(0.1, Math.round(q * 10) / 10)
  return `${p.toLocaleString('fr-FR')}\u00a0pièce${p > 1 ? 's' : ''}`
}

/** Short unit label next to a quantity field. */
export const unitLabel = (unit: Unit | undefined) => (unit === 'piece' ? 'pièce(s)' : 'g')
/** What an ingredient's macros are given for. */
export const perLabel = (unit: Unit) => (unit === 'piece' ? 'pièce' : '100 g')

/** When an out-of-stock dish will be deleted ("supprimé dans 2 jours", "supprimé dans 5 h"). */
export function deletedIn(at: string, from = Date.now()): string {
  const hours = Math.ceil((new Date(at).getTime() - from) / 3_600_000)
  // Due: the server deletes it at its next hourly run.
  if (hours <= 0) return "supprimé d'ici une heure"
  // In hours below two days: rounded to the day, a deadline could be half a day off.
  if (hours < 48) return `supprimé dans ${hours}\u00a0h`
  return `supprimé dans ${Math.floor(hours / 24)}\u00a0jours`
}
