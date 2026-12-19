// The recipe editor's state and rules, without the components: lines, steps, totals and the checks
// run before saving (the same rules as the server, worded for the form).
import type { Food, ItemInput, Macros, OwnFood, RecipeItem, Unit } from './api'
import { fmtQty, perLabel, unitLabel } from './format'
import { num, valid } from './numbers'

export type Values = { kcal: number | ''; protein: number | ''; carbs: number | ''; fat: number | '' }

/**
 * A recipe line: its own copy of a food's values, per 100 g or per piece. The key is stable:
 * removing a line does not shift the pickers' state, and steps point at it.
 */
export type Line = {
  key: number
  /** Saved line (kept on save, with the steps using it). */
  id?: string
  name: string
  unit: Unit
  quantity: number | ''
  values: Values
  /** Origin: a reference food (with its values per 100 g once known, to count it by piece). */
  food?: { id: number; name: string; per100?: Macros }
  piece_grams: number | ''
  /** Origin: one of the user's own foods. */
  own_food?: { id: string; name: string }
  /** Saved with values changed by hand. */
  edited: boolean
  /** Values typed in this editor: sent as they are. */
  dirty: boolean
  /** Source picked (or taken again) in this editor: the server copies its values on save. */
  recopy: boolean
  /** A typed line to add to the user's own foods on save. */
  saveOwn: boolean
}
export type StepLink = { line: number; quantity: number | '' }
/** The key keeps a moved step's textarea (and focus) attached. */
export type EditStep = { key: number; text: string; items: StepLink[] }

let keys = 0
export const nextKey = () => keys++
const noValues = (): Values => ({ kcal: '', protein: '', carbs: '', fat: '' })
export const newLine = (): Line => ({ key: nextKey(), name: '', unit: 'g', quantity: '', values: noValues(), piece_grams: '', edited: false, dirty: false, recopy: false, saveOwn: false })

/** A line as saved. */
export function fromItem(i: RecipeItem): Line {
  return {
    ...newLine(),
    id: i.id,
    name: i.name,
    unit: i.unit,
    quantity: i.quantity,
    values: { ...i.per_unit },
    food: i.food ?? undefined,
    piece_grams: i.piece_grams ?? '',
    own_food: i.own_food ?? undefined,
    edited: i.edited,
  }
}

/** A reference food's values for the unit: per 100 g, or per piece of `pieceGrams`. */
export function foodValues(per100: Macros, unit: Unit, pieceGrams: number | ''): Values {
  if (unit === 'g') return { ...per100 }
  const k = num(pieceGrams) / 100
  if (!(k > 0)) return noValues()
  return { kcal: per100.kcal * k, protein: per100.protein * k, carbs: per100.carbs * k, fat: per100.fat * k }
}

/** Fills a line from a reference food (its unit and piece weight kept when it had some). */
export function pickFood(l: Line, f: Food) {
  if (!l.name.trim() || l.food || l.own_food) l.name = f.name
  Object.assign(l, { food: { id: f.id, name: f.name, per100: f }, own_food: undefined, dirty: false, recopy: true, saveOwn: false, edited: false })
  l.values = foodValues(f, l.unit, l.piece_grams)
}

/** Fills a line from one of the user's own foods (its unit with it). */
export function pickOwn(l: Line, f: OwnFood) {
  if (!l.name.trim() || l.food || l.own_food) l.name = f.name
  Object.assign(l, { own_food: { id: f.id, name: f.name }, food: undefined, piece_grams: '', unit: f.unit, dirty: false, recopy: true, saveOwn: false, edited: false })
  l.values = { kcal: f.kcal, protein: f.protein, carbs: f.carbs, fat: f.fat }
}

/** Values changed by hand on a line with an origin. */
export const isEdited = (l: Line) => !!(l.food || l.own_food) && (l.dirty || (l.edited && !l.recopy))

/** Live totals from the lines' values (the server computes the same). */
export function totals(lines: Line[]) {
  return lines.reduce(
    (t, l) => {
      const q = num(l.quantity)
      const v = [l.values.kcal, l.values.protein, l.values.carbs, l.values.fat].map(num)
      if (!(q > 0) || !v.every(valid)) return t
      const k = l.unit === 'piece' ? q : q / 100
      return { kcal: t.kcal + v[0]! * k, protein: t.protein + v[1]! * k, carbs: t.carbs + v[2]! * k, fat: t.fat + v[3]! * k }
    },
    { kcal: 0, protein: 0, carbs: 0, fat: 0 },
  )
}

/** Lines left empty (no name, no quantity) are ignored when saving. */
export const dropEmpty = (lines: Line[]) => lines.filter((l) => l.name.trim() || String(l.quantity).trim() !== '')

export type Checked = {
  items: ItemInput[]
  steps: { text: string; items: { item: number; quantity: number | null }[] }[]
}

/** What to send for a line: kept as is, its source copied again, or its values. */
export function itemInput(l: Line): ItemInput {
  const base: ItemInput = { ...(l.id ? { id: l.id } : {}), quantity: num(l.quantity), name: l.name.trim(), unit: l.unit }
  const origin: Partial<ItemInput> = l.food
    ? { food_id: l.food.id, ...(l.unit === 'piece' && num(l.piece_grams) > 0 ? { piece_grams: num(l.piece_grams) } : {}) }
    : l.own_food
      ? { own_food_id: l.own_food.id }
      : {}
  if (l.dirty || (!l.food && !l.own_food)) {
    const [kcal, protein, carbs, fat] = [l.values.kcal, l.values.protein, l.values.carbs, l.values.fat].map(num)
    return { ...base, ...origin, kcal, protein, carbs, fat }
  }
  if (l.recopy || !l.id) return { ...base, ...origin }
  return base
}

/**
 * Checks the lines (after `dropEmpty`) and steps before saving. Returns the message to show, or
 * the recipe's items and steps; step links to a line no longer in the recipe are left out.
 */
export function check(lines: Line[], steps: EditStep[]): string | Checked {
  const label = (l: Line) => l.name.trim() || 'Une ligne'
  for (const l of lines) {
    if (!l.name.trim()) return 'Chaque ligne doit avoir un nom.'
    const q = num(l.quantity)
    if (!(q > 0)) return `${label(l)} : indique une quantité positive.`
    if (!Number.isInteger(q)) return `${label(l)} : quantité en nombre entier (${unitLabel(l.unit)}).`
    if (l.unit === 'piece' && q > 1000) return `${label(l)} : 1 000 pièces au plus.`
    if (l.food && l.unit === 'piece' && (l.recopy || l.dirty) && !(num(l.piece_grams) > 0))
      return `${label(l)} : indique le poids d'une pièce en grammes.`
    const typed = l.dirty || (!l.food && !l.own_food)
    if (typed && ![l.values.kcal, l.values.protein, l.values.carbs, l.values.fat].map(num).every(valid))
      return `${label(l)} : renseigne les valeurs pour ${perLabel(l.unit)} (nombres positifs).`
  }
  const index = new Map(lines.map((l, n) => [l.key, n]))
  const stepList = steps
    .filter((s) => s.text.trim())
    .map((s) => ({
      text: s.text.trim(),
      items: s.items
        .filter((x) => index.has(x.line))
        .map((x) => ({ item: index.get(x.line)!, quantity: String(x.quantity).trim() === '' ? null : num(x.quantity) })),
    }))
  if (stepList.some((s) => [...s.text].length > 1000)) return 'Une étape fait au plus 1 000 caractères.'
  // Partial quantities: each > 0, and together at most the line's quantity (same rule as the server).
  const parts = new Map<number, number>()
  for (const x of stepList.flatMap((s) => s.items)) {
    if (x.quantity === null) continue
    if (!(x.quantity > 0) || !Number.isInteger(x.quantity)) return `Quantité d'étape pour ${label(lines[x.item]!)} : un nombre entier positif.`
    parts.set(x.item, (parts.get(x.item) ?? 0) + x.quantity)
  }
  for (const [n, sum] of parts) {
    const l = lines[n]!
    if (sum > num(l.quantity) + 1e-9) return `${label(l)} : les quantités des étapes dépassent celle de la recette (${fmtQty(num(l.quantity), l.unit)}).`
  }
  if (stepList.length > 100) return '100 étapes au plus.'
  return { items: lines.map(itemInput), steps: stepList }
}
