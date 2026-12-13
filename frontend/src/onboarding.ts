// Choices of the onboarding questionnaire (#119), as shown on each step.
import type { Answers, SportKind } from './api'
import { num, valid } from './numbers'

export const sexItems = [
  { value: 'male', label: 'Homme' },
  { value: 'female', label: 'Femme' },
  { value: 'unspecified', label: 'Je préfère ne pas dire', description: 'Moyenne des deux formules' },
]

export const bodyItems = [
  { value: 'very_lean', label: 'Très sec', description: 'Muscles bien visibles' },
  { value: 'lean', label: 'Sec', description: 'Plutôt athlétique' },
  { value: 'average', label: 'Moyen' },
  { value: 'overweight', label: 'Un peu enveloppé' },
  { value: 'obese', label: 'Nettement enveloppé' },
  { value: 'unknown', label: 'Je ne sais pas', description: 'Estimé depuis la taille, le poids et l\'âge' },
]

export const workItems = [
  { value: 'seated', label: 'Assis', description: 'Bureau, télétravail, conduite' },
  { value: 'seated_moving', label: 'Assis, avec des déplacements', description: 'Enseignant, trajets à pied ou à vélo' },
  { value: 'standing', label: 'Debout, en marchant', description: 'Vente, soins, service, cuisine' },
  { value: 'manual', label: 'Manuel', description: 'Artisan, magasinier, jardinier' },
  { value: 'heavy_manual', label: 'Manuel lourd', description: 'Bâtiment, agriculture, déménagement' },
]

export const walkingItems = [
  { value: 'low', label: 'Peu' },
  { value: 'medium', label: 'Un peu chaque jour' },
  { value: 'high', label: 'Beaucoup', description: 'Plus d\'une heure par jour' },
]

export const sportItems = [
  { value: true, label: 'Je note mes séances', description: 'Chaque séance notée ajoute la moitié de sa dépense à l\'objectif du jour (recommandé)' },
  { value: false, label: 'Je ne note pas mes séances', description: 'Ton sport habituel est inclus dans l\'objectif de tous les jours' },
]

export const kindItems = [
  { value: 'walking', label: 'Marche rapide' },
  { value: 'cycling', label: 'Vélo' },
  { value: 'running', label: 'Course' },
  { value: 'swimming', label: 'Natation' },
  { value: 'strength', label: 'Musculation' },
  { value: 'team_sport', label: 'Sport collectif' },
  { value: 'other', label: 'Autre' },
]

export const aimItems = [
  { value: 'lose', label: 'Perdre du poids' },
  { value: 'maintain', label: 'Garder mon poids' },
  { value: 'gain', label: 'Prendre du poids', description: 'Prise de muscle' },
]

export const conditionItems = [
  { value: 'pregnant', label: 'Enceinte ou allaitante' },
  { value: 'diabetes', label: 'Diabète traité' },
  { value: 'kidney', label: 'Maladie rénale' },
  { value: 'eating_disorder', label: 'Antécédent de trouble alimentaire' },
]

export const steps = ['Toi', 'Silhouette', 'Activité', 'Sport', 'But', 'Santé', 'Résultat']

// The answers as typed: numbers may be '' while editing.
export type Draft = Omit<Answers, 'birth_year' | 'height_cm' | 'weight_kg' | 'body_fat_pct' | 'sports'> & {
  birth_year: number | ''
  height_cm: number | ''
  weight_kg: number | ''
  body_fat_pct: number | ''
  sports: { kind: SportKind; sessions_per_week: number | ''; minutes: number | '' }[]
}

export const newDraft = (): Draft => ({
  sex: 'male',
  birth_year: '',
  height_cm: '',
  weight_kg: '',
  body: 'unknown',
  body_fat_pct: '',
  work: 'seated',
  walking: 'medium',
  logs_sport: true,
  sports: [],
  aim: 'maintain',
  pace_kg_week: 0.5,
  adjust_pct: 0,
  conditions: [],
})

/** Saved answers back into the form. */
export const fromAnswers = (a: Answers): Draft => ({ ...a, body_fat_pct: a.body_fat_pct ?? '', sports: a.sports.map((s) => ({ ...s })) })

/** The answers to send, or the message to show. `year`: the current year (adults only). */
export function toAnswers(a: Draft, year: number): Answers | string {
  const [birth, height, weight] = [a.birth_year, a.height_cm, a.weight_kg].map(num)
  if (!Number.isInteger(birth) || birth! < 1900 || birth! > year) return 'Indique ton année de naissance.'
  if (year - birth! < 18) return 'Le questionnaire est réservé aux adultes.'
  if (!valid(height) || height! < 120 || height! > 230) return 'Indique ta taille en cm (120 à 230).'
  if (!valid(weight) || weight! < 30 || weight! > 300) return 'Indique ton poids en kg.'
  const fat = a.body_fat_pct === '' ? null : num(a.body_fat_pct)
  if (fat !== null && (!valid(fat) || fat < 3 || fat > 70)) return 'Masse grasse : entre 3 et 70 %.'
  const sports = a.logs_sport ? [] : a.sports.map((s) => ({ kind: s.kind, sessions_per_week: num(s.sessions_per_week) ?? 0, minutes: num(s.minutes) ?? 0 }))
  return {
    sex: a.sex,
    birth_year: birth!,
    height_cm: height!,
    weight_kg: weight!,
    body: a.body,
    body_fat_pct: fat,
    work: a.work,
    walking: a.walking,
    logs_sport: a.logs_sport,
    sports,
    aim: a.aim,
    pace_kg_week: a.aim === 'maintain' ? 0 : a.pace_kg_week,
    adjust_pct: a.adjust_pct,
    conditions: a.conditions,
  }
}

/** The step holding the field a message is about, to go back to it (else the current step). */
export function stepOf(msg: string, current: number) {
  return /taille|poids|naissance|adultes/.test(msg) ? 0 : /grasse/.test(msg) ? 1 : current
}

/** What stops leaving `step` with "Suivant", if anything. */
export function checkStep(step: number, a: Draft, year: number): string | null {
  if (step === 0) {
    const ans = toAnswers(a, year)
    if (typeof ans === 'string' && stepOf(ans, 0) === 0) return ans
  }
  if (step === 3 && !a.logs_sport) {
    if (!a.sports.length) return 'Ajoute ton sport habituel, ou choisis « Je note mes séances ».'
    if (a.sports.some((s) => !(num(s.sessions_per_week) > 0) || !(num(s.minutes) > 0))) return 'Indique le nombre de séances et leur durée.'
  }
  return null
}

/** Pace choices for an aim (kg per week). */
export const paces = (aim: Answers['aim']) => (aim === 'gain' ? [0.1, 0.25, 0.4] : [0.25, 0.5, 0.75, 1])
