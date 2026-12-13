import { describe, expect, it } from 'vitest'
import { checkStep, fromAnswers, newDraft, paces, stepOf, toAnswers, type Draft } from './onboarding'

const draft = (over: Partial<Draft> = {}): Draft => ({ ...newDraft(), birth_year: 1990, height_cm: 175, weight_kg: 75, ...over })

describe('onboarding', () => {
  it('turns a complete draft into answers, without sports when sessions are logged', () => {
    const ans = toAnswers(draft({ sports: [{ kind: 'running', sessions_per_week: 2, minutes: 45 }] }), 2026)
    expect(ans).toMatchObject({ birth_year: 1990, height_cm: 175, weight_kg: 75, body_fat_pct: null, sports: [], pace_kg_week: 0 })
    expect(fromAnswers(ans as Exclude<typeof ans, string>)).toMatchObject({ body_fat_pct: '', birth_year: 1990 })
  })

  it('keeps the pace only when the aim changes the weight', () => {
    expect(toAnswers(draft({ aim: 'lose', pace_kg_week: 0.75 }), 2026)).toMatchObject({ pace_kg_week: 0.75 })
    expect(toAnswers(draft({ aim: 'maintain', pace_kg_week: 0.75 }), 2026)).toMatchObject({ pace_kg_week: 0 })
    expect(paces('gain')).toEqual([0.1, 0.25, 0.4])
    expect(paces('lose')).toContain(0.5)
  })

  it('sends each missing answer back to its step', () => {
    for (const [over, step] of [[{ birth_year: '' }, 0], [{ birth_year: 2015 }, 0], [{ height_cm: 300 }, 0], [{ body_fat_pct: 90 }, 1]] as const) {
      const msg = toAnswers(draft(over as Partial<Draft>), 2026)
      expect(typeof msg).toBe('string')
      expect(stepOf(msg as string, 5)).toBe(step)
    }
  })

  it('checks a step before leaving it', () => {
    expect(checkStep(0, draft({ weight_kg: '' }), 2026)).toMatch(/poids/)
    // Body fat is checked on its own step, not on the first one.
    expect(checkStep(0, draft({ body_fat_pct: 90 }), 2026)).toBeNull()
    expect(checkStep(3, draft({ logs_sport: false }), 2026)).toMatch(/sport habituel/)
    expect(checkStep(3, draft({ logs_sport: false, sports: [{ kind: 'running', sessions_per_week: '', minutes: 30 }] }), 2026)).toMatch(/séances/)
    expect(checkStep(3, draft({ logs_sport: false, sports: [{ kind: 'running', sessions_per_week: 2, minutes: 30 }] }), 2026)).toBeNull()
  })
})
