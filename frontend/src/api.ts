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

export interface Goals extends Macros {
  weight_kg: number | null
  /** Usual sport already in the goal: logged activities add no bonus. */
  sport_in_goal: boolean
  /** Recomputed goals applied automatically, at most once every 7 days (#194). */
  auto_adjust: boolean
}

/** An automatic adjustment of the goals (#194). */
export interface Adjustment {
  id: string
  day: string
  at: string
  goals_before: Macros
  goals_after: Macros
  weight_kg: number | null
  body_fat_pct: number | null
  undone_on: string | null
  seen_at: string | null
}

// Onboarding questionnaire (#119): mirrors pantrium_core::profile.
export type Sex = 'male' | 'female' | 'unspecified'
export type Work = 'seated' | 'seated_moving' | 'standing' | 'manual' | 'heavy_manual'
export type Walking = 'low' | 'medium' | 'high'
export type Body = 'very_lean' | 'lean' | 'average' | 'overweight' | 'obese' | 'unknown'
export type SportKind = 'walking' | 'cycling' | 'running' | 'swimming' | 'strength' | 'team_sport' | 'other'
export type Aim = 'lose' | 'maintain' | 'gain'
export type Condition = 'pregnant' | 'diabetes' | 'kidney' | 'eating_disorder'
export interface Sport { kind: SportKind; sessions_per_week: number; minutes: number }
export interface Answers {
  sex: Sex
  birth_year: number
  height_cm: number
  weight_kg: number
  body: Body
  body_fat_pct?: number | null
  work: Work
  walking: Walking
  logs_sport: boolean
  sports: Sport[]
  aim: Aim
  pace_kg_week: number
  adjust_pct: number
  conditions: Condition[]
}
export interface Estimate extends Macros {
  age: number
  bmi: number
  body_fat_pct: number
  reference_weight_kg: number
  bmr_mifflin: number
  bmr_cunningham: number | null
  bmr: number
  pal: number
  sport_kcal: number
  adjust_pct: number
  maintenance: number
  aim: Aim
  pace_kg_week: number
  floor_applied: boolean
  sport_in_goal: boolean
  warnings: string[]
}
export interface Profile { answers: Answers | null; dismissed: boolean }

// Weigh-ins (#124).
export interface WeightPoint { day: string; kg: number; note: string | null; trend: number }
/** One day's body measurements (#186): circumferences in cm, body fat in %; absent ones are null. */
export interface Measurement {
  day: string
  /** Body fat, in % (#192). */
  body_fat_pct: number | null
  neck: number | null
  shoulders: number | null
  chest: number | null
  waist: number | null
  hips: number | null
  arm_left: number | null
  arm_right: number | null
  thigh_left: number | null
  thigh_right: number | null
  calf_left: number | null
  calf_right: number | null
  note: string | null
}
/** Measurements to log: absent = kept, null = cleared (the same day completes its entry). */
export type MeasurementInput = { day?: string } & Partial<Omit<Measurement, 'day'>>
export interface Expenditure {
  ready: boolean
  missing: string | null
  from: string | null
  to: string | null
  weigh_ins: number
  logged_days: number
  span_days: number
  intake: number | null
  slope_kg_week: number | null
  observed: number | null
  sport: number
  expected: number | null
  gap: number | null
  trend_kg: number | null
  profile_weight_kg: number | null
  /** Mean body fat of the readings of the last 28 days (at least 2), in %. */
  body_fat_trend: number | null
  proposal: { adjust_pct: number; answers: Answers; estimate: Estimate } | null
  /** Goals recomputed with the trends of weight and body fat (#193); never with `proposal`. */
  update: GoalUpdate | null
}
export interface Delta { before: number | null; after: number }
export interface GoalUpdate {
  answers: Answers
  estimate: Estimate
  kcal_change: number
  weight_kg: Delta | null
  body_fat_pct: Delta | null
}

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
  /** Goals just adjusted automatically, not acknowledged yet. */
  goals_adjusted: Adjustment | null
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
  /** Out of stock, with the automatic cleanup on: when it will be deleted unless restocked. */
  deletes_at: string | null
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

export interface User { id: string; email: string; first_name: string | null; last_name: string | null; is_admin: boolean; must_change_password: boolean }
/** What an admin sees of an account (#144), and nothing else. */
export interface AdminAccount { id: string; email: string; created_at: string; last_login_at: string | null; state: 'active' | 'disabled' | 'anonymized'; role: 'user' | 'admin' }
/** "Marie Durand", or the address when no name is set. */
export const displayName = (u: User) => [u.first_name, u.last_name].filter(Boolean).join(' ') || u.email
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
/** One of the user's own foods (absent from the reference table); recipes copy its values. */
export interface OwnFood extends Macros {
  id: string
  name: string
  unit: Unit
  created_at: string
}
export type NewOwnFood = Macros & { name: string; unit: Unit }

/** Reference food (Ciqual), values per 100 g. */
export interface Food extends Macros {
  id: number
  name: string
  group: string
  /** A value was missing in the source (counted as 0). */
  incomplete: boolean
}
export interface FoodSearch {
  /** Attribution to show with the results, null without data. */
  source: string | null
  /** The user's own foods matching. */
  own: OwnFood[]
  foods: Food[]
}

export interface StepItem {
  /** The recipe line used. */
  item_id: string
  name: string
  unit: Unit
  /** Partial quantity in the line's unit; null = the line's whole quantity. */
  quantity: number | null
}
export interface Step { text: string; items: StepItem[] }
/** `item`: position of the line in the recipe's items (the list sent with it). */
export interface StepInput { text: string; items: { item: number; quantity?: number | null }[] }
/** A recipe line: its own copy of a food's values (`per_unit`, per 100 g or per piece). */
export interface RecipeItem {
  id: string
  name: string
  unit: Unit
  /** In the line's unit. */
  quantity: number
  per_unit: Macros
  /** For the quantity. */
  macros: Macros
  /** Where the values were copied from (null when typed, or gone). */
  food: { id: number; name: string } | null
  piece_grams: number | null
  own_food: { id: string; name: string } | null
  /** Values changed by hand after the copy. */
  edited: boolean
}
/**
 * A line to save: `id` keeps an existing line (its values too, unless new ones are given);
 * `food_id` / `own_food_id` without values copies the source; the four values type them.
 */
export interface ItemInput {
  id?: string
  quantity: number
  name?: string
  unit?: Unit
  food_id?: number
  piece_grams?: number
  own_food_id?: string
  kcal?: number
  protein?: number
  carbs?: number
  fat?: number
}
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
  items: ItemInput[]
  /** Replaces the whole list; empty steps are dropped by the server. */
  steps: (string | StepInput)[]
}

export class ApiError extends Error {
  /** `body`: the error response as sent (`{error, ...}`), for the fields beyond the message. */
  constructor(public status: number, message: string, public body: Record<string, unknown> = {}) { super(message) }
}

/** Text to show for a failed call: the API's own message, or a generic one when it was not reached. */
export function errorMessage(e: unknown, fallback = "Impossible de joindre l'API."): string {
  return e instanceof ApiError ? e.message : fallback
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
    // An administrator reset the password while the app was open: only the password form is left.
    if (res.status === 403 && err.must_change_password === true) onMustChangePassword()
    throw new ApiError(res.status, err.error ?? res.statusText, err)
  }
  return res.status === 204 ? (undefined as T) : res.json()
}

/** Called on any 401 so the app can show the login screen. */
let onUnauthorized: () => void = () => {}
export const setUnauthorizedHandler = (f: () => void) => { onUnauthorized = f }
/** Called on a 403 `{must_change_password: true}` so the app can show the password form. */
let onMustChangePassword: () => void = () => {}
export const setMustChangePasswordHandler = (f: () => void) => { onMustChangePassword = f }

export const api = {
  me: () => req<User>('GET', '/auth/me'),
  adminUsers: () => req<AdminAccount[]>('GET', '/admin/users'),
  adminResetPassword: (id: string) => req<{ password: string }>('POST', `/admin/users/${id}/reset-password`),
  adminDisable: (id: string) => req<AdminAccount>('POST', `/admin/users/${id}/disable`),
  adminEnable: (id: string) => req<AdminAccount>('POST', `/admin/users/${id}/enable`),
  adminAnonymize: (id: string) => req<AdminAccount>('POST', `/admin/users/${id}/anonymize`),
  adminDelete: (id: string, email: string) => req<void>('DELETE', `/admin/users/${id}`, { email }),
  health: () => req<{ ok: boolean; version: string }>('GET', '/health'),
  login: (email: string, password: string) => req<User>('POST', '/auth/login', { email, password }),
  signup: (a: { email: string; password: string; first_name?: string; last_name?: string }) => req<User>('POST', '/auth/signup', a),
  authConfig: () => req<{ signup: boolean }>('GET', '/auth/config'),
  updateMe: (p: { first_name?: string | null; last_name?: string | null }) => req<User>('PATCH', '/auth/me', p),
  changePassword: (current: string, next: string) => req<{ ok: boolean }>('POST', '/auth/password', { current, new: next }),
  logout: () => req<void>('POST', '/auth/logout'),
  tokens: () => req<ApiToken[]>('GET', '/tokens'),
  createToken: (name: string) => req<ApiToken & { secret: string }>('POST', '/tokens', { name }),
  renameToken: (id: string, name: string) => req<ApiToken>('PATCH', `/tokens/${id}`, { name }),
  revokeToken: (id: string) => req<void>('DELETE', `/tokens/${id}`),
  day: (day: string) => req<DaySummary>('GET', `/days/${day}`),
  range: (from: string, to: string) => req<DayTotal[]>('GET', `/days?from=${from}&to=${to}`),
  createMeal: (m: NewMeal) => req<Meal>('POST', '/meals', m),
  createActivity: (a: NewActivity) => req<Activity>('POST', '/activities', a),
  goals: () => req<Goals>('GET', '/goals'),
  updateGoals: (p: Partial<Macros> & { weight_kg?: number | null; auto_adjust?: boolean }) => req<Goals>('PATCH', '/goals', p),
  adjustments: () => req<Adjustment[]>('GET', '/goals/adjustments'),
  undoAdjustment: (id: string) => req<Goals>('POST', `/goals/adjustments/${id}/undo`),
  seenAdjustment: (id: string) => req<Adjustment>('POST', `/goals/adjustments/${id}/seen`),
  profile: () => req<Profile>('GET', '/profile'),
  estimate: (a: Answers) => req<Estimate>('POST', '/profile/estimate', a),
  applyProfile: (p: Macros & { answers: Answers }) => req<Goals>('POST', '/profile/apply', p),
  dismissProfile: () => req<Profile>('POST', '/profile/dismiss'),
  saveAnswers: (answers: Answers) => req<Profile>('PUT', '/profile/answers', { answers }),
  weights: (from: string, to: string) => req<WeightPoint[]>('GET', `/weights?from=${from}&to=${to}`),
  logWeight: (w: { day: string; kg: number; note: string | null }) => req<Omit<WeightPoint, 'trend'>>('POST', '/weights', w),
  deleteWeight: (day: string) => req<void>('DELETE', `/weights/${day}`),
  expenditure: () => req<Expenditure>('GET', '/weights/expenditure'),
  measurements: (from: string, to: string) => req<Measurement[]>('GET', `/measurements?from=${from}&to=${to}`),
  logMeasurements: (m: MeasurementInput) => req<Measurement>('POST', '/measurements', m),
  deleteMeasurements: (day: string) => req<void>('DELETE', `/measurements/${day}`),
  ownFoods: () => req<OwnFood[]>('GET', '/foods/mine'),
  createOwnFood: (f: NewOwnFood) => req<OwnFood>('POST', '/foods/mine', f),
  updateOwnFood: (id: string, f: Partial<NewOwnFood>) => req<OwnFood>('PATCH', `/foods/mine/${id}`, f),
  deleteOwnFood: (id: string) => req<void>('DELETE', `/foods/mine/${id}`),
  food: (id: number) => req<Food>('GET', `/foods/${id}`),
  searchFoods: (q: string, limit = 20) =>
    req<FoodSearch>('GET', `/foods?q=${encodeURIComponent(q)}&limit=${limit}`),
  recipes: () => req<Recipe[]>('GET', '/recipes'),
  createRecipe: (r: RecipeInput) => req<Recipe>('POST', '/recipes', r),
  updateRecipe: (id: string, r: Partial<RecipeInput>) => req<Recipe>('PATCH', `/recipes/${id}`, r),
  deleteRecipe: (id: string) => req<void>('DELETE', `/recipes/${id}`),
  duplicateRecipe: (id: string, b: { name?: string } = {}) => req<Recipe>('POST', `/recipes/${id}/duplicate`, b),
  cookRecipe: (id: string, b: { scale: number; portions: number }) => req<Dish>('POST', `/recipes/${id}/cook`, b),
  refreshRecipeItem: (id: string, item: string) => req<Recipe>('POST', `/recipes/${id}/items/${item}/refresh`),
  updateMeal: (id: string, p: MealPatch) => req<Meal>('PATCH', `/meals/${id}`, p),
  deleteMeal: (id: string) => req<void>('DELETE', `/meals/${id}`),
  updateActivity: (id: string, p: ActivityPatch) => req<Activity>('PATCH', `/activities/${id}`, p),
  deleteActivity: (id: string) => req<void>('DELETE', `/activities/${id}`),
  dishes: () => req<Dish[]>('GET', '/dishes'),
  createDish: (d: NewDish) => req<Dish>('POST', '/dishes', d),
  updateDish: (id: string, p: DishPatch) => req<Dish>('PATCH', `/dishes/${id}`, p),
  deleteDish: (id: string) => req<void>('DELETE', `/dishes/${id}`),
  dishCleanup: () => req<{ enabled: boolean }>('GET', '/dishes/cleanup'),
  setDishCleanup: (enabled: boolean) => req<{ enabled: boolean }>('PUT', '/dishes/cleanup', { enabled }),
  adjustStock: (id: string, delta: number) => req<Dish>('POST', `/dishes/${id}/stock`, { delta }),
  eatDish: (id: string, b: { day: string; slot?: Slot; portions?: number }) =>
    req<{ meal: Meal; dish: Dish }>('POST', `/dishes/${id}/eat`, b),
}
