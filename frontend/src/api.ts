export type Slot = 'breakfast' | 'lunch' | 'snack' | 'dinner'

export interface Macros { kcal: number; protein: number; carbs: number; fat: number }

export interface Meal extends Macros {
  id: string
  day: string
  slot: Slot
  name: string
  description: string
  note: string | null
  dish_id: string | null
  portions: number | null
  created_at: string
}

export interface Activity {
  id: string
  day: string
  name: string
  minutes: number | null
  kcal: number
  note: string | null
  created_at: string
}

export interface Goals extends Macros { weight_kg: number | null }

export interface DaySummary {
  day: string
  totals: Macros
  base_goals: Goals
  bonus: { burned: number; kcal: number; carbs: number; fat: number }
  goals: Macros
  remaining_kcal: number
  split_pct: { protein: number; carbs: number; fat: number } | null
  slots: { slot: Slot; kcal: number }[]
  meals: Meal[]
  activities: Activity[]
}

export interface DayTotal extends Macros { day: string; burned: number; goal_kcal: number }

export type MealPatch = Partial<Pick<Meal, 'day' | 'slot' | 'name' | 'description' | 'kcal' | 'protein' | 'carbs' | 'fat'>> & { note?: string }
export type ActivityPatch = Partial<Pick<Activity, 'day' | 'name' | 'kcal'>> & { minutes?: number | null; note?: string }

export class ApiError extends Error {
  constructor(public status: number, message: string) { super(message) }
}

async function req<T>(method: string, path: string, body?: unknown): Promise<T> {
  const res = await fetch('/api' + path, {
    method,
    headers: body === undefined ? undefined : { 'content-type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  if (!res.ok) {
    const err = await res.json().catch(() => ({ error: res.statusText }))
    throw new ApiError(res.status, err.error ?? res.statusText)
  }
  return res.status === 204 ? (undefined as T) : res.json()
}

export const api = {
  day: (day: string) => req<DaySummary>('GET', `/days/${day}`),
  range: (from: string, to: string) => req<DayTotal[]>('GET', `/days?from=${from}&to=${to}`),
  updateMeal: (id: string, p: MealPatch) => req<Meal>('PATCH', `/meals/${id}`, p),
  deleteMeal: (id: string) => req<void>('DELETE', `/meals/${id}`),
  updateActivity: (id: string, p: ActivityPatch) => req<Activity>('PATCH', `/activities/${id}`, p),
  deleteActivity: (id: string) => req<void>('DELETE', `/activities/${id}`),
}
