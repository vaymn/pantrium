import { describe, expect, it } from 'vitest'
import type { Food, Ingredient } from './api'
import { check, dropEmpty, ingredientMap, newLine, recipeQuantities, totals, type EditStep, type Line } from './recipeEditor'

const ing = (id: string, unit: 'g' | 'piece', kcal: number): Ingredient => ({ id, name: id, unit, kcal, protein: 0, carbs: 0, fat: 0, food: null, piece_grams: null, created_at: '' })
const riz = ing('riz', 'g', 130)
const oeuf = ing('oeuf', 'piece', 70)
const line = (ingredient_id: string, quantity: number | '', extra: Partial<Line> = {}): Line => ({ ...newLine(ingredient_id), quantity, ...extra })
const step = (text: string, items: EditStep['items'] = []): EditStep => ({ key: 0, text, items })
const food: Food = { id: 1, name: 'Carotte', group: 'légumes', incomplete: false, kcal: 40, protein: 1, carbs: 8, fat: 0 }

describe('recipe editor', () => {
  it('totals per 100 g or per piece, reference foods included', () => {
    const lines = [line('riz', 200), line('oeuf', 2), line('food:f1', 1, { food, unit: 'piece', piece_grams: 50 })]
    const byId = ingredientMap([riz, oeuf], lines)
    expect(totals(lines, byId).kcal).toBeCloseTo(260 + 140 + 20)
  })

  it('returns items and steps, dropping links to ingredients no longer in the recipe', () => {
    const lines = [line('riz', 200)]
    const r = check(lines, [step('  Cuire  ', [{ ingredient_id: 'riz', quantity: 100 }, { ingredient_id: 'oeuf', quantity: '' }]), step(' ')], ingredientMap([riz, oeuf], lines))
    expect(r).toEqual({ items: [{ ingredient_id: 'riz', quantity: 200 }], steps: [{ text: 'Cuire', items: [{ ingredient_id: 'riz', quantity: 100 }] }] })
  })

  it('refuses what the server would refuse, with a message for the form', () => {
    const byId = ingredientMap([riz, oeuf], [])
    expect(check([line('riz', '')], [], byId)).toMatch(/quantité positive/)
    expect(check([line('riz', 12.5)], [], byId)).toMatch(/riz : quantité en nombre entier \(g\)/)
    expect(check([line('riz', 100)], [step('a', [{ ingredient_id: 'riz', quantity: 60 }]), step('b', [{ ingredient_id: 'riz', quantity: 60 }])], byId)).toMatch(/dépassent/)
    expect(check([line('food:f1', 1, { food, unit: 'piece' })], [], byId)).toMatch(/poids d'une pièce/)
    const twice = [line('food:f1', 100, { food }), line('food:f1', 1, { food, unit: 'piece', piece_grams: 50 })]
    expect(check(twice, [], ingredientMap([], twice))).toMatch(/deux lignes/)
  })

  it('checks step quantities, lengths and counts, first error first', () => {
    const byId = ingredientMap([riz], [])
    const lines = [line('riz', 100)]
    expect(check(lines, [step('a', [{ ingredient_id: 'riz', quantity: 2.5 }])], byId)).toMatch(/Quantité d'étape pour riz/)
    expect(check(lines, [step('a', [{ ingredient_id: 'riz', quantity: 0 }])], byId)).toMatch(/Quantité d'étape/)
    expect(check(lines, [step('é'.repeat(1001))], byId)).toMatch(/1 000 caractères/)
    expect(check(lines, Array.from({ length: 101 }, () => step('x')), byId)).toBe('100 étapes au plus.')
    // Two errors: the line's comes first.
    expect(check([line('riz', 1.5)], [step('é'.repeat(1001))], byId)).toMatch(/nombre entier/)
  })

  it('keeps a step link to an ingredient on several lines, drops one whose line was emptied', () => {
    const lines = dropEmpty([line('riz', 100), line('riz', 50), line('', ''), line('oeuf', 2)])
    expect(lines).toHaveLength(3)
    const r = check(lines.slice(0, 2), [step('a', [{ ingredient_id: 'riz', quantity: 150 }, { ingredient_id: 'oeuf', quantity: '' }])], ingredientMap([riz, oeuf], lines))
    expect(r).toMatchObject({ steps: [{ items: [{ ingredient_id: 'riz', quantity: 150 }] }] })
  })

  it('sums the quantities of an ingredient on several lines', () => {
    expect(recipeQuantities([line('riz', 100), line('riz', 50), line('', 10)])).toEqual(new Map([['riz', 150]]))
  })
})
