// One URL per view, so any view can be bookmarked, shared or reloaded, and back / forward work.
// App.vue renders the views itself (no <RouterView>): the URL is the state it reads, the routes
// only name and validate it. Invalid parameters fall back cleanly to the parent view.
import { createRouter, createWebHistory, type RouteLocationNormalized } from 'vue-router'
import { defineComponent } from 'vue'
import { iso, today } from './format'

const Empty = defineComponent({ render: () => null })

/** A real calendar date, not in the future (the day view does not go past today). */
export function validDay(d: string) {
  return /^\d{4}-\d{2}-\d{2}$/.test(d) && iso(new Date(`${d}T12:00:00`)) === d && d <= today()
}
/** YYYY-MM with a real month. */
export function validMonth(m: string) {
  return /^\d{4}-(0[1-9]|1[0-2])$/.test(m)
}
const param = (to: RouteLocationNormalized, k: string) => String(to.params[k] ?? '')

export const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: '/', redirect: '/jour' },
    { path: '/jour/:date?', name: 'day', component: Empty, beforeEnter: (to) => !to.params.date || validDay(param(to, 'date')) || '/jour' },
    { path: '/calendrier/:month?', name: 'calendar', component: Empty, beforeEnter: (to) => !to.params.month || validMonth(param(to, 'month')) || '/calendrier' },
    { path: '/historique', name: 'history', component: Empty },
    { path: '/recettes', name: 'recipes', component: Empty },
    // The former ingredients sub-tab: own foods now have their page (/aliments).
    { path: '/recettes/ingredients', redirect: '/recettes' },
    { path: '/recettes/:id', name: 'recipe', component: Empty },
    { path: '/plats', name: 'dishes', component: Empty },
    // The user's own foods, opened from the menu (no tab of their own).
    { path: '/aliments', name: 'own-foods', component: Empty },
    { path: '/objectifs/questionnaire', name: 'onboarding', component: Empty },
    // Account pages, opened from the menu (no tab of their own).
    { path: '/compte', redirect: '/compte/profil' },
    { path: '/compte/profil', name: 'account-profile', component: Empty },
    { path: '/compte/parametres', name: 'account-settings', component: Empty },
    { path: '/compte/:rest(.*)*', redirect: '/compte/profil' },
    // Administrators only (App.vue sends anyone else to /jour).
    { path: '/admin', name: 'admin', component: Empty },
    // Logged out only (App.vue sends a logged-in user to /jour).
    { path: '/inscription', name: 'signup', component: Empty },
    { path: '/:rest(.*)*', redirect: '/jour' },
  ],
})
