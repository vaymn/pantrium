import { describe, expect, it } from 'vitest'
import { intakeState } from './calendar'

describe('intakeState', () => {
  it.each([
    [1899, 'under'],
    [1900, 'target'],
    [2100, 'target'],
    [2101, 'over'],
    [2500, 'over'],
    [2501, 'far-over'],
  ])('%i kcal for a goal of 2000 is %s', (kcal, state) => {
    expect(intakeState(kcal, 2000)).toBe(state)
  })
})
