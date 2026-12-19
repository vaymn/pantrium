import { describe, expect, it } from 'vitest'
import type { Food, OwnFood, RecipeItem } from './api'
import { check, dropEmpty, fromItem, isEdited, itemInput, newLine, pickFood, pickOwn, totals, type EditStep, type Line } from './recipeEditor'

const egg: Food = { id: 3, name: 'Œuf, cru', group: 'oeufs', incomplete: false, kcal: 140, protein: 12.5, carbs: 0.5, fat: 10 }
const skyr: OwnFood = { id: 'o1', name: 'Skyr', unit: 'g', kcal: 60, protein: 10, carbs: 4, fat: 0.2, created_at: '' }
const typed = (name: string, quantity: number | '', kcal: number | '' = 100, extra: Partial<Line> = {}): Line => ({
  ...newLine(),
  name,
  quantity,
  values: { kcal, protein: 1, carbs: 2, fat: 3 },
  ...extra,
})
const step = (text: string, items: EditStep['items'] = []): EditStep => ({ key: 0, text, items })
const saved: RecipeItem = {
  id: 'l1',
  name: 'Riz',
  unit: 'g',
  quantity: 200,
  per_unit: { kcal: 350, protein: 7, carbs: 77, fat: 1 },
  macros: { kcal: 700, protein: 14, carbs: 154, fat: 2 },
  food: { id: 1, name: 'Riz, cru' },
  piece_grams: null,
  own_food: null,
  edited: false,
}

describe('recipe editor', () => {
  it('copies a reference food per 100 g or per piece, and an own food with its unit', () => {
    const l = { ...newLine(), quantity: 2 as const, unit: 'piece' as const, piece_grams: 50 as const }
    pickFood(l, egg)
    expect(l.name).toBe('Œuf, cru')
    expect(l.values.kcal).toBeCloseTo(70)
    expect(itemInput(l)).toEqual({ quantity: 2, name: 'Œuf, cru', unit: 'piece', food_id: 3, piece_grams: 50 })
    const o = { ...typed('Mon skyr', 150), unit: 'piece' as const }
    pickOwn(o, skyr)
    // A name given by hand stays; the own food's unit replaces the line's.
    expect([o.name, o.unit, o.values.kcal]).toEqual(['Mon skyr', 'g', 60])
    expect(itemInput(o)).toEqual({ quantity: 150, name: 'Mon skyr', unit: 'g', own_food_id: 'o1' })
    expect(totals([l, o]).kcal).toBeCloseTo(140 + 90)
  })

  it('sends a saved line as kept, its values when typed, its source when taken again', () => {
    const l = fromItem(saved)
    expect(itemInput(l)).toEqual({ id: 'l1', quantity: 200, name: 'Riz', unit: 'g' })
    l.values.kcal = 340
    l.dirty = true
    expect(isEdited(l)).toBe(true)
    expect(itemInput(l)).toEqual({ id: 'l1', quantity: 200, name: 'Riz', unit: 'g', food_id: 1, kcal: 340, protein: 7, carbs: 77, fat: 1 })
    Object.assign(l, { dirty: false, recopy: true })
    expect(isEdited(l)).toBe(false)
    expect(itemInput(l)).toEqual({ id: 'l1', quantity: 200, name: 'Riz', unit: 'g', food_id: 1 })
    // A typed line always sends its values; saved as edited, it shows so until taken again.
    expect(itemInput(typed('Sel', 2, 0))).toMatchObject({ kcal: 0, protein: 1 })
    expect(isEdited(fromItem({ ...saved, edited: true }))).toBe(true)
    expect(isEdited(typed('Sel', 2))).toBe(false)
  })

  it('returns items and steps, steps by position, dropping links to lines no longer there', () => {
    const a = typed('Riz', 200)
    const b = typed('Sel', 2)
    const r = check([b, a], [step('  Cuire  ', [{ line: a.key, quantity: 100 }, { line: 999, quantity: '' }]), step(' ')])
    expect(r).toMatchObject({ steps: [{ text: 'Cuire', items: [{ item: 1, quantity: 100 }] }] })
    expect(typeof r !== 'string' && r.items.map((i) => i.name)).toEqual(['Sel', 'Riz'])
  })

  it('refuses what the server would refuse, with a message for the form', () => {
    expect(check([typed('Riz', '')], [])).toMatch(/quantité positive/)
    expect(check([typed('Riz', 12.5)], [])).toMatch(/Riz : quantité en nombre entier \(g\)/)
    expect(check([typed('', 12)], [])).toMatch(/un nom/)
    expect(check([typed('Riz', 100, '')], [])).toMatch(/valeurs pour 100 g/)
    expect(check([{ ...typed('Œuf', 1001), unit: 'piece' }], [])).toMatch(/1 000 pièces/)
    const pieceless = { ...newLine(), quantity: 1 as const, unit: 'piece' as const }
    pickFood(pieceless, egg)
    expect(check([pieceless], [])).toMatch(/poids d'une pièce/)
    const a = typed('Riz', 100)
    expect(check([a], [step('a', [{ line: a.key, quantity: 60 }]), step('b', [{ line: a.key, quantity: 60 }])])).toMatch(/dépassent/)
  })

  it('checks step quantities, lengths and counts, first error first', () => {
    const a = typed('Riz', 100)
    expect(check([a], [step('a', [{ line: a.key, quantity: 2.5 }])])).toMatch(/Quantité d'étape pour Riz/)
    expect(check([a], [step('a', [{ line: a.key, quantity: 0 }])])).toMatch(/Quantité d'étape/)
    expect(check([a], [step('é'.repeat(1001))])).toMatch(/1 000 caractères/)
    expect(check([a], Array.from({ length: 101 }, () => step('x')))).toBe('100 étapes au plus.')
    // Two errors: the line's comes first.
    expect(check([typed('Riz', 1.5)], [step('é'.repeat(1001))])).toMatch(/nombre entier/)
  })

  it('drops empty lines only', () => {
    expect(dropEmpty([typed('Riz', 100), newLine(), typed('', 5)])).toHaveLength(2)
  })
})
