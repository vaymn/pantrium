// The recipe editor's state and rules, without the components: lines, steps, totals and the checks
// run before saving (the same rules as the server, worded for the form).
import type { Food, Ingredient, Unit } from './api'
import { fmtQty, unitLabel } from './format'
import { num } from './numbers'

/**
 * A line holds one of the user's ingredients, or a reference food (`food:<code>`) that becomes an
 * ingredient when the recipe is saved: its unit and piece weight are chosen on the line.
 * The key is stable: removing a line does not shift the pickers' state.
 */
export type Line = { key: number; ingredient_id: string; quantity: number | ''; food?: Food; unit: Unit; piece_grams: number | '' }
export type StepLink = { ingredient_id: string; quantity: number | '' }
/** The key keeps a moved step's textarea (and focus) attached. */
export type EditStep = { key: number; text: string; items: StepLink[] }

let keys = 0
export const nextKey = () => keys++
export const newLine = (ingredient_id = ''): Line => ({ key: nextKey(), ingredient_id, quantity: '', unit: 'g', piece_grams: '' })

/** A reference food line, counted as an ingredient with the food's values for the chosen unit. */
export function asIngredient(l: Line): Ingredient | undefined {
  const f = l.food
  if (!f) return undefined
  const k = l.unit === 'piece' ? num(l.piece_grams) / 100 || 0 : 1
  return { id: l.ingredient_id, name: f.name, unit: l.unit, kcal: f.kcal * k, protein: f.protein * k, carbs: f.carbs * k, fat: f.fat * k, food: { id: f.id, name: f.name }, piece_grams: null, created_at: '' }
}

/** Every ingredient a line can point at, reference foods of the lines included. */
export function ingredientMap(ingredients: Ingredient[], lines: Line[]): Map<string, Ingredient> {
  const m = new Map(ingredients.map((i) => [i.id, i]))
  for (const l of lines) {
    const v = l.ingredient_id.startsWith('food:') ? asIngredient(l) : undefined
    if (v) m.set(l.ingredient_id, v)
  }
  return m
}

/** Quantity of each ingredient in the recipe as edited. */
export function recipeQuantities(lines: Line[]): Map<string, number> {
  const m = new Map<string, number>()
  for (const it of lines) if (it.ingredient_id) m.set(it.ingredient_id, (m.get(it.ingredient_id) ?? 0) + (num(it.quantity) > 0 ? num(it.quantity) : 0))
  return m
}

/** Live totals from the ingredients' macros per 100 g or per piece (the server computes the same). */
export function totals(lines: Line[], byId: Map<string, Ingredient>) {
  return lines.reduce(
    (t, it) => {
      const ing = byId.get(it.ingredient_id)
      const q = num(it.quantity)
      if (!ing || !(q > 0)) return t
      const k = ing.unit === 'piece' ? q : q / 100
      return { kcal: t.kcal + ing.kcal * k, protein: t.protein + ing.protein * k, carbs: t.carbs + ing.carbs * k, fat: t.fat + ing.fat * k }
    },
    { kcal: 0, protein: 0, carbs: 0, fat: 0 },
  )
}

/** Lines left empty (no ingredient, no quantity) are ignored when saving. */
export const dropEmpty = (lines: Line[]) => lines.filter((it) => it.ingredient_id || String(it.quantity).trim() !== '')

export type Checked = {
  items: { ingredient_id: string; quantity: number }[]
  steps: { text: string; items: { ingredient_id: string; quantity: number | null }[] }[]
}

/**
 * Checks the lines (after `dropEmpty`) and steps before saving. Returns the message to
 * show, or the recipe's items and steps; step links to an ingredient no longer in the recipe are
 * left out.
 */
export function check(lines: Line[], steps: EditStep[], byId: Map<string, Ingredient>): string | Checked {
  const name = (id: string) => byId.get(id)?.name ?? '?'
  const unit = (id: string) => byId.get(id)?.unit ?? 'g'
  const pieceless = lines.find((it) => it.food && it.unit === 'piece' && !(num(it.piece_grams) > 0))
  if (pieceless) return `${pieceless.food!.name} : indique le poids d'une pièce en grammes.`
  const twice = lines.find((a, i) => a.food && lines.some((b, j) => j !== i && b.ingredient_id === a.ingredient_id && (b.unit !== a.unit || num(b.piece_grams) !== num(a.piece_grams))))
  if (twice) return `${twice.food!.name} est sur deux lignes comptées différemment : garde une seule façon de le compter.`
  const items = lines.map((it) => ({ ingredient_id: it.ingredient_id, quantity: num(it.quantity) }))
  if (items.some((it) => !it.ingredient_id || !(it.quantity > 0))) return 'Chaque ligne doit avoir un ingrédient et une quantité positive.'
  const frac = items.find((it) => !Number.isInteger(it.quantity))
  if (frac) return `${name(frac.ingredient_id)} : quantité en nombre entier (${unitLabel(unit(frac.ingredient_id))}).`
  const qty = recipeQuantities(lines)
  const stepList = steps
    .filter((s) => s.text.trim())
    .map((s) => ({
      text: s.text.trim(),
      items: s.items.filter((l) => qty.has(l.ingredient_id)).map((l) => ({ ingredient_id: l.ingredient_id, quantity: String(l.quantity).trim() === '' ? null : num(l.quantity) })),
    }))
  if (stepList.some((s) => [...s.text].length > 1000)) return 'Une étape fait au plus 1 000 caractères.'
  // Partial quantities: each > 0, and together at most the recipe's quantity (same rule as the server).
  const parts = new Map<string, number>()
  for (const l of stepList.flatMap((s) => s.items)) {
    if (l.quantity === null) continue
    if (!(l.quantity > 0) || !Number.isInteger(l.quantity)) return `Quantité d'étape pour ${name(l.ingredient_id)} : un nombre entier positif.`
    parts.set(l.ingredient_id, (parts.get(l.ingredient_id) ?? 0) + l.quantity)
  }
  const over = [...parts].find(([id, g]) => g > (qty.get(id) ?? 0) + 1e-9)
  if (over) return `${name(over[0])} : les quantités des étapes dépassent celle de la recette (${fmtQty(qty.get(over[0]) ?? 0, unit(over[0]))}).`
  if (stepList.length > 100) return '100 étapes au plus.'
  return { items, steps: stepList }
}
