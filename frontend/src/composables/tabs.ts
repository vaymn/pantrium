import { computed, ref } from 'vue'
import { router } from '../router'

export type View = 'day' | 'calendar' | 'history' | 'recipes' | 'dishes' | 'own-foods' | 'onboarding' | 'account' | 'admin'
const VIEW_OF: Record<string, View> = { day: 'day', calendar: 'calendar', history: 'history', recipes: 'recipes', recipe: 'recipes', dishes: 'dishes', 'own-foods': 'own-foods', onboarding: 'onboarding', 'account-profile': 'account', 'account-settings': 'account', admin: 'admin' }
const BASE: Record<View, string> = { day: '/jour', calendar: '/calendrier', history: '/historique', recipes: '/recettes', dishes: '/plats', 'own-foods': '/aliments', onboarding: '/objectifs/questionnaire', account: '/compte/profil', admin: '/admin' }
const viewOf = (name: unknown): View => VIEW_OF[String(name)] ?? 'day'

/** The view shown, read from the URL (router.ts). */
export const view = computed(() => viewOf(router.currentRoute.value.name))

// Each tab reopens where it was left (day viewed, month, period). An open recipe is not
// kept: the tab reopens on the list.
const lastPath = ref<Partial<Record<View, string>>>({})
router.afterEach((to) => {
  if (to.name === 'signup') return
  const v = viewOf(to.name)
  lastPath.value[v] = to.name === 'recipe' ? '/recettes' : to.fullPath
})

/** Goes to a tab, where it was left. */
export function openTab(v: View) {
  return router.push(lastPath.value[v] ?? BASE[v])
}
/** The tab reopens on its base URL (e.g. the day view on today). */
export function resetTab(v: View) {
  delete lastPath.value[v]
}
export function resetTabs() {
  lastPath.value = {}
}
