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

export interface DayTotal extends Macros {
  day: string
  burned: number
  activity_count: number
  goal_kcal: number
  goal_protein: number
  goal_carbs: number
  goal_fat: number
}

export type MealPatch = Partial<Pick<Meal, 'day' | 'slot' | 'name' | 'description' | 'kcal' | 'protein' | 'carbs' | 'fat'>> & { note?: string }
export type ActivityPatch = Partial<Pick<Activity, 'day' | 'name' | 'kcal'>> & { minutes?: number | null; note?: string }

export type DishKind = 'batch' | 'recurring'

export interface Dish extends Macros {
  id: string
  kind: DishKind
  name: string
  description: string
  default_slot: Slot | null
  portions: number | null
  portions_left: number | null
  created_at: string
  last_used_at: string | null
  available: boolean
  recipe_id: string | null
}

export interface NewDish extends Macros {
  kind: DishKind
  name: string
  description?: string
  default_slot?: Slot | null
  portions?: number
  macros_for?: 'portion' | 'total'
}

export type DishPatch = Partial<Macros & { name: string; description: string; portions: number; portions_left: number }> & {
  default_slot?: Slot | null
}

export interface User { id: string; name: string }
export interface ApiToken { id: string; name: string; created_at: string; last_used_at: string | null }

export interface NewMeal extends Macros {
  day: string
  slot: Slot
  name: string
  description?: string
  note?: string | null
}

export interface NewActivity {
  day: string
  name: string
  minutes?: number | null
  kcal: number
  note?: string | null
}

/** By weight (macros per 100 g, quantities in grams) or by piece (macros per piece, quantities in pieces). */
export type Unit = 'g' | 'piece'
export interface Ingredient extends Macros {
  id: string
  name: string
  unit: Unit
  created_at: string
}
export type NewIngredient = Macros & { name: string; unit: Unit }

export interface StepItem {
  ingredient_id: string
  ingredient: string
  unit: Unit
  /** Partial quantity in the ingredient's unit; null = the recipe's whole quantity. */
  quantity: number | null
}
export interface Step { text: string; items: StepItem[] }
export interface StepInput { text: string; items: { ingredient_id: string; quantity?: number | null }[] }
/** `quantity` is in the ingredient's unit. */
export interface RecipeItem { ingredient_id: string; ingredient: string; unit: Unit; quantity: number; macros: Macros }
export interface Recipe {
  id: string
  name: string
  description: string
  portions: number
  default_slot: Slot | null
  items: RecipeItem[]
  /** Ordered method. */
  steps: Step[]
  total: Macros
  per_portion: Macros
  created_at: string
}
export interface RecipeInput {
  name: string
  description: string
  portions: number
  default_slot: Slot | null
  items: { ingredient_id: string; quantity: number }[]
  /** Replaces the whole list; empty steps are dropped by the server. */
  steps: (string | StepInput)[]
}

export class ApiError extends Error {
  constructor(public status: number, message: string) { super(message) }
}

async function req<T>(method: string, path: string, body?: unknown): Promise<T> {
  const res = await fetch('/api' + path, {
    method,
    headers: body === undefined ? undefined : { 'content-type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  if (res.status === 401 && path !== '/auth/login') onUnauthorized()
  if (!res.ok) {
    const err = await res.json().catch(() => ({ error: res.statusText }))
    throw new ApiError(res.status, err.error ?? res.statusText)
  }
  return res.status === 204 ? (undefined as T) : res.json()
}

/** Called on any 401 so the app can show the login screen. */
let onUnauthorized: () => void = () => {}
export const setUnauthorizedHandler = (f: () => void) => { onUnauthorized = f }

export const api = {
  me: () => req<User>('GET', '/auth/me'),
  login: (name: string, password: string) => req<User>('POST', '/auth/login', { name, password }),
  logout: () => req<void>('POST', '/auth/logout'),
  tokens: () => req<ApiToken[]>('GET', '/tokens'),
  createToken: (name: string) => req<ApiToken & { secret: string }>('POST', '/tokens', { name }),
  revokeToken: (id: string) => req<void>('DELETE', `/tokens/${id}`),
  day: (day: string) => req<DaySummary>('GET', `/days/${day}`),
  range: (from: string, to: string) => req<DayTotal[]>('GET', `/days?from=${from}&to=${to}`),
  createMeal: (m: NewMeal) => req<Meal>('POST', '/meals', m),
  createActivity: (a: NewActivity) => req<Activity>('POST', '/activities', a),
  goals: () => req<Goals>('GET', '/goals'),
  updateGoals: (p: Partial<Macros> & { weight_kg?: number | null }) => req<Goals>('PATCH', '/goals', p),
  ingredients: () => req<Ingredient[]>('GET', '/ingredients'),
  createIngredient: (i: NewIngredient) => req<Ingredient>('POST', '/ingredients', i),
  updateIngredient: (id: string, i: Partial<NewIngredient>) => req<Ingredient>('PATCH', `/ingredients/${id}`, i),
  deleteIngredient: (id: string) => req<void>('DELETE', `/ingredients/${id}`),
  recipes: () => req<Recipe[]>('GET', '/recipes'),
  createRecipe: (r: RecipeInput) => req<Recipe>('POST', '/recipes', r),
  updateRecipe: (id: string, r: Partial<RecipeInput>) => req<Recipe>('PATCH', `/recipes/${id}`, r),
  deleteRecipe: (id: string) => req<void>('DELETE', `/recipes/${id}`),
  duplicateRecipe: (id: string, b: { name?: string } = {}) => req<Recipe>('POST', `/recipes/${id}/duplicate`, b),
  cookRecipe: (id: string, b: { scale: number; portions: number }) => req<Dish>('POST', `/recipes/${id}/cook`, b),
  updateMeal: (id: string, p: MealPatch) => req<Meal>('PATCH', `/meals/${id}`, p),
  deleteMeal: (id: string) => req<void>('DELETE', `/meals/${id}`),
  updateActivity: (id: string, p: ActivityPatch) => req<Activity>('PATCH', `/activities/${id}`, p),
  deleteActivity: (id: string) => req<void>('DELETE', `/activities/${id}`),
  dishes: () => req<Dish[]>('GET', '/dishes'),
  createDish: (d: NewDish) => req<Dish>('POST', '/dishes', d),
  updateDish: (id: string, p: DishPatch) => req<Dish>('PATCH', `/dishes/${id}`, p),
  deleteDish: (id: string) => req<void>('DELETE', `/dishes/${id}`),
  adjustStock: (id: string, delta: number) => req<Dish>('POST', `/dishes/${id}/stock`, { delta }),
  eatDish: (id: string, b: { day: string; slot?: Slot; portions?: number }) =>
    req<{ meal: Meal; dish: Dish }>('POST', `/dishes/${id}/eat`, b),
}
