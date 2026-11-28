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
