// Calendar day states: a day's intake against that day's adjusted goal.
export type Intake = 'under' | 'target' | 'over' | 'far-over'

// Within ±5 % of the goal is on target; up to 25 % above is a moderate excess, beyond is a large one.
export function intakeState(kcal: number, goal: number): Intake {
  const ratio = kcal / goal
  if (ratio < 0.95) return 'under'
  if (ratio <= 1.05) return 'target'
  return ratio <= 1.25 ? 'over' : 'far-over'
}
