// Body measurements (#186): the fields in display order, with their labels.
import type { Measurement } from './api'

export type MeasureKey = Exclude<keyof Measurement, 'day' | 'note'>

export const measures: { key: MeasureKey; label: string }[] = [
  { key: 'waist', label: 'Tour de taille' },
  { key: 'hips', label: 'Hanches' },
  { key: 'chest', label: 'Poitrine' },
  { key: 'neck', label: 'Cou' },
  { key: 'shoulders', label: 'Épaules' },
  { key: 'arm_left', label: 'Bras gauche' },
  { key: 'arm_right', label: 'Bras droit' },
  { key: 'thigh_left', label: 'Cuisse gauche' },
  { key: 'thigh_right', label: 'Cuisse droite' },
  { key: 'calf_left', label: 'Mollet gauche' },
  { key: 'calf_right', label: 'Mollet droit' },
]

export const labelOf = (k: MeasureKey) => measures.find((m) => m.key === k)!.label

/** The measurements present in an entry, in display order. */
export const present = (m: Measurement) => measures.filter((f) => m[f.key] !== null)
