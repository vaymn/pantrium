// Body measurements (#186): the fields in display order, with their labels, unit and range.
// Body fat (#192) is in %, the rest are circumferences in cm.
import type { Measurement } from './api'
import { fmt1 } from './format'

export type MeasureKey = Exclude<keyof Measurement, 'day' | 'note'>
export interface Measure { key: MeasureKey; label: string; unit: 'cm' | '%'; min: number; max: number }

const cm = (key: MeasureKey, label: string): Measure => ({ key, label, unit: 'cm', min: 10, max: 300 })
export const bodyFat: Measure = { key: 'body_fat_pct', label: 'Masse grasse', unit: '%', min: 3, max: 70 }
/** Circumferences only, in display order. */
export const circumferences: Measure[] = [
  cm('waist', 'Tour de taille'),
  cm('hips', 'Hanches'),
  cm('chest', 'Poitrine'),
  cm('neck', 'Cou'),
  cm('shoulders', 'Épaules'),
  cm('arm_left', 'Bras gauche'),
  cm('arm_right', 'Bras droit'),
  cm('thigh_left', 'Cuisse gauche'),
  cm('thigh_right', 'Cuisse droite'),
  cm('calf_left', 'Mollet gauche'),
  cm('calf_right', 'Mollet droit'),
]
export const measures: Measure[] = [bodyFat, ...circumferences]

/** The measurements present in an entry, in display order. */
export const present = (m: Measurement) => measures.filter((f) => m[f.key] !== null)

/** A change between two readings: "−1,5 cm", "+0,4 point", "−1,2 points". */
export function signedChange(v: number, m: Measure) {
  const r = Math.round(v * 10) / 10
  const sign = r > 0 ? '+' : r < 0 ? '−' : '±'
  const unit = m.unit === 'cm' ? 'cm' : Math.abs(r) >= 2 ? 'points' : 'point'
  return `${sign}${fmt1(Math.abs(r))} ${unit}`
}
