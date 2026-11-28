// Saved cooking-mode progress, per recipe, for the browser session.
export const cookingKey = (recipeId: string) => `pantrium:cooking:${recipeId}`

/** Clears the saved progress (the dish was cooked): the next opening starts over. */
export function forgetCooking(recipeId: string) {
  try {
    sessionStorage.removeItem(cookingKey(recipeId))
  } catch {
    /* no storage */
  }
}
