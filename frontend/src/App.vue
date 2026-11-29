<script setup lang="ts">
import { computed, defineAsyncComponent, onBeforeUnmount, onMounted, ref, watch, watchEffect } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { api, setUnauthorizedHandler, type DaySummary, type DayTotal, type Dish, type User } from './api'
import AccountSheet from './components/AccountSheet.vue'
import AddActivitySheet from './components/AddActivitySheet.vue'
import AddMealSheet from './components/AddMealSheet.vue'
import GoalsSheet from './components/GoalsSheet.vue'
import WeightSheet from './components/WeightSheet.vue'
// Secondary views load on demand (they pull in UTable and the recipe editors).
const HistoryView = defineAsyncComponent(() => import('./components/HistoryView.vue'))
const RecipesView = defineAsyncComponent(() => import('./components/RecipesView.vue'))
const CalendarView = defineAsyncComponent(() => import('./components/CalendarView.vue'))
const Onboarding = defineAsyncComponent(() => import('./components/Onboarding.vue'))
import LoginView from './components/LoginView.vue'
import DishList from './components/DishList.vue'
import DishSheet from './components/DishSheet.vue'
import EditSheet, { type Editing } from './components/EditSheet.vue'
import SummaryCard from './components/SummaryCard.vue'
import WeekChart from './components/WeekChart.vue'
import { fr } from '@nuxt/ui/locale'
import type { TabsItem } from '@nuxt/ui'
import { addDays, fmt, fmt1, parse, SLOTS, today } from './format'

// `now` is today's date, kept current so the view follows midnight.
const now = ref(today())
const route = useRoute()
const router = useRouter()
// The URL is the state (router.ts): `/jour` follows today across midnight, `/jour/<date>` stays.
// Other views have no date: adding a meal from the Plats tab is for today.
const day = computed(() => (route.name === 'day' && route.params.date ? String(route.params.date) : now.value))
function setDay(d: string) {
  router.push(d >= now.value ? '/jour' : `/jour/${d}`)
}
const summary = ref<DaySummary | null>(null)
const week = ref<DayTotal[]>([])
const error = ref('')
// undefined = checking the session, null = logged out
const user = ref<User | null | undefined>(undefined)
const accountOpen = ref(false)
const editing = ref<Editing | null>(null)
const dishes = ref<Dish[]>([])
// undefined = closed, null = new dish
const dishOpen = ref<Dish | null | undefined>(undefined)
type View = 'day' | 'calendar' | 'history' | 'recipes' | 'dishes' | 'onboarding'
const VIEW_OF: Record<string, View> = { day: 'day', calendar: 'calendar', history: 'history', recipes: 'recipes', ingredients: 'recipes', recipe: 'recipes', dishes: 'dishes', onboarding: 'onboarding' }
const view = computed<View>(() => VIEW_OF[String(route.name)] ?? 'day')
// Each tab reopens where it was left (day viewed, month, period, sub-tab), as before the URLs.
const BASE: Record<View, string> = { day: '/jour', calendar: '/calendrier', history: '/historique', recipes: '/recettes', dishes: '/plats', onboarding: '/objectifs/questionnaire' }
const lastPath = ref<Partial<Record<View, string>>>({})
watch(() => route.fullPath, (p) => (lastPath.value[view.value] = view.value === 'recipes' && route.name === 'recipe' ? '/recettes' : p), { immediate: true })
const tab = computed({ get: () => view.value, set: (v: View) => void router.push(lastPath.value[v] ?? BASE[v]) })
const TITLES: Record<View, string> = { day: 'Jour', calendar: 'Calendrier', history: 'Historique', recipes: 'Recettes', dishes: 'Plats', onboarding: 'Questionnaire' }
const tabs: TabsItem[] = [
  { label: 'Jour', value: 'day', icon: 'i-iconoir-sun-light' },
  { label: 'Calendrier', value: 'calendar', icon: 'i-iconoir-calendar' },
  { label: 'Historique', value: 'history', icon: 'i-iconoir-graph-up' },
  { label: 'Recettes', value: 'recipes', icon: 'i-iconoir-book' },
  { label: 'Plats', value: 'dishes', icon: 'i-iconoir-cutlery' },
]
// Bumped after every save so the history view reloads too.
const revision = ref(0)
// Which creation sheet is open.
const adding = ref<'meal' | 'activity' | 'goals' | 'weight' | null>(null)
// Dish preselected in the add-meal form (Manger in the dish list).
const eating = ref<Dish | null>(null)
function eatDish(d: Dish) {
  // The Plats tab shows no date: `day` is today there, not the day last viewed, and the Jour tab
  // then reopens on today, where the meal went.
  if (view.value === 'dishes') lastPath.value.day = '/jour'
  eating.value = d
  adding.value = 'meal'
}
// Onboarding banner: shown while the questionnaire was never answered nor put off.
const offerOnboarding = ref(false)
async function loadProfile() {
  try {
    const p = await api.profile()
    offerOnboarding.value = !p.answers && !p.dismissed
  } catch {
    offerOnboarding.value = false
  }
}
async function dismissOnboarding() {
  offerOnboarding.value = false
  try {
    await api.dismissProfile()
  } catch {
    // Shown again on the next visit: harmless.
  }
}
function onboarded() {
  offerOnboarding.value = false
  revision.value++
  load()
}
function onAdded() {
  adding.value = null
  revision.value++
  load()
}

const title = computed(() => {
  const t = now.value
  const label = day.value === t ? "Aujourd'hui" : day.value === addDays(t, -1) ? 'Hier' : parse(day.value).toLocaleDateString('fr-FR', { weekday: 'long' })
  return label.charAt(0).toUpperCase() + label.slice(1)
})
const subtitle = computed(() => parse(day.value).toLocaleDateString('fr-FR', { day: 'numeric', month: 'long', year: 'numeric' }))
// Bookmark names. The recipes view names its open recipe itself.
watchEffect(() => {
  if (view.value === 'recipes' && route.name === 'recipe') return
  const what = view.value === 'day' && route.params.date ? subtitle.value : TITLES[view.value]
  document.title = user.value ? `${what} · Pantrium` : 'Pantrium'
})

const groups = computed(() =>
  SLOTS.map(([slot, label]) => ({
    slot,
    label,
    meals: summary.value?.meals.filter((m) => m.slot === slot) ?? [],
    kcal: summary.value?.slots.find((s) => s.slot === slot)?.kcal ?? 0,
  })).filter((g) => g.meals.length),
)

async function load() {
  if (!user.value) return
  if (view.value === 'dishes') return loadDishes()
  const d = day.value
  try {
    const [s, w, ds] = await Promise.all([api.day(d), api.range(addDays(d, -6), d), api.dishes()])
    if (d !== day.value) return
    summary.value = s
    week.value = w
    dishes.value = ds
    error.value = ''
  } catch {
    if (d === day.value) error.value = "Impossible de joindre l'API."
  }
}

// The Plats tab only needs the dishes.
async function loadDishes() {
  try {
    dishes.value = await api.dishes()
    error.value = ''
  } catch {
    error.value = "Impossible de joindre l'API."
  }
}

// Reload on a new day or when coming back to the day view (entries may have been added meanwhile,
// e.g. by the agent). One watcher, so openDay changing both triggers a single load.
watch([day, view], () => (view.value === 'day' || view.value === 'dishes') && load())
// Logged out (or session expired): drop everything shown for the previous user.
function signedOut(explicit = false) {
  // An expired session keeps the URL (logging in comes back to it); logging out starts over.
  user.value = null
  accountOpen.value = false
  dishOpen.value = undefined
  editing.value = null
  adding.value = null
  eating.value = null
  offerOnboarding.value = false
  summary.value = null
  week.value = []
  dishes.value = []
  // Last, once every form is closed (the navigation guard below lets it through then).
  if (explicit === true) {
    lastPath.value = {}
    router.replace('/jour')
  }
}
setUnauthorizedHandler(() => signedOut())
// Back / forward while a form is open closes the form instead of changing the view under it (a
// meal being added would otherwise land on the day navigated to).
const removeGuard = router.beforeEach(() => {
  if (!adding.value && !editing.value && dishOpen.value === undefined && !accountOpen.value) return true
  adding.value = null
  eating.value = null
  editing.value = null
  dishOpen.value = undefined
  accountOpen.value = false
  return false
})
onBeforeUnmount(removeGuard)
onMounted(async () => {
  try {
    user.value = await api.me()
    load()
    loadProfile()
  } catch {
    user.value = null
  }
})
function onLogged(u: User) {
  user.value = u
  error.value = ''
  load()
  loadProfile()
}
// The agent logs entries through MCP: refresh when the tab comes back.
// If the date changed while the tab was open, follow it when the user was on "today".
function tick() {
  const t = today()
  if (t === now.value) return false
  const before = day.value
  now.value = t
  return day.value !== before // followed midnight: the watcher reloads
}
function onVisible() {
  if (document.visibilityState !== 'visible') return
  if (!tick()) load()
}
let timer: ReturnType<typeof setInterval> | undefined
onMounted(() => {
  document.addEventListener('visibilitychange', onVisible)
  timer = setInterval(tick, 60_000)
})
onBeforeUnmount(() => {
  document.removeEventListener('visibilitychange', onVisible)
  clearInterval(timer)
})

// From the calendar: show that day.
function openDay(d: string) {
  setDay(d)
}

function onSaved() {
  editing.value = null
  load()
}
</script>

<template>
  <UApp :toaster="{ position: 'bottom-center' }" :locale="fr">
    <main v-if="user === null" class="page"><LoginView @logged="onLogged" /></main>
    <main v-else-if="user" class="page">
      <header class="flex items-center justify-between gap-3">
        <!-- The active tab carries its own pill: the library's indicator is positioned from a JS
             measure of the labels, which went wrong while the web font loaded or after a reload.
             Phones: five tabs do not fit with their labels, so inactive tabs show their icon only
             (the label stays for screen readers). -->
        <UTabs v-model="tab" :items="tabs" :content="false" size="md" variant="pill" role="group" aria-label="Vue" :ui="{
            indicator: 'hidden',
            trigger: 'grow-0 px-3 rounded-full data-[state=active]:bg-primary data-[state=active]:text-inverted',
            label: 'max-sm:group-data-[state=inactive]:sr-only',
          }"
        />
        <div class="flex items-center gap-2">
          <UButton class="hidden sm:inline-flex" variant="ghost" icon="i-iconoir-triangle-flag" @click="adding = 'goals'">Objectifs</UButton>
          <UButton variant="soft" color="neutral" icon="i-iconoir-menu" aria-label="Compte et accès MCP" @click="accountOpen = true" />
        </div>
      </header>

      <Onboarding v-if="view === 'onboarding'" @saved="onboarded" />
      <HistoryView v-else-if="view === 'history'" :today="now" :revision="revision" />
      <RecipesView v-else-if="view === 'recipes'" @cooked="load" />
      <CalendarView v-else-if="view === 'calendar'" :today="now" :revision="revision" @open="openDay" />
      <section v-else-if="view === 'dishes'" class="mx-auto flex w-full max-w-2xl flex-col gap-4">
        <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
        <DishList manage :dishes="dishes" @changed="load" @open="(d) => (dishOpen = d)" @eat="eatDish" />
      </section>

      <template v-else>
        <div class="flex items-center justify-between gap-2 mx-auto w-full max-w-lg">
          <UButton variant="soft" color="neutral" icon="i-iconoir-nav-arrow-left" aria-label="Jour précédent" @click="setDay(addDays(day, -1))" />
          <div class="text-center">
            <h1 class="text-xl font-bold text-highlighted">{{ title }}</h1>
            <p class="text-sm text-muted">{{ subtitle }}</p>
          </div>
          <UButton variant="soft" color="neutral" icon="i-iconoir-nav-arrow-right" aria-label="Jour suivant" :disabled="day >= now" @click="setDay(addDays(day, 1))" />
        </div>

        <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
        <!-- Onboarding offered once: until answered or "Plus tard". -->
        <UAlert
          v-if="offerOnboarding"
          color="primary"
          variant="soft"
          icon="i-iconoir-triangle-flag"
          title="Calcule tes objectifs"
          description="Quelques questions (taille, poids, activité, but) pour te proposer un objectif adapté."
          :actions="[
            { label: 'Commencer', to: '/objectifs/questionnaire' },
            { label: 'Plus tard', color: 'neutral', variant: 'ghost', onClick: dismissOnboarding },
          ]"
        />

        <div v-if="summary" class="layout">
          <SummaryCard class="area-summary" :s="summary" />

          <div class="area-entries">
            <div class="col">
              <UButton block size="lg" icon="i-iconoir-plus" @click="eating = null; adding = 'meal'">Ajouter un repas</UButton>
              <UEmpty v-if="!summary.meals.length" variant="soft" icon="i-iconoir-cutlery" description="Aucun repas noté ce jour-là." />
              <UCard v-for="g in groups" :key="g.slot" class="slot">
                <template #header>
                  <div class="flex items-baseline justify-between">
                    <h2 class="font-bold text-highlighted">{{ g.label }}</h2>
                    <span class="text-sm text-muted num">{{ fmt(g.kcal) }} kcal</span>
                  </div>
                </template>
                <button v-for="m in g.meals" :key="m.id" type="button" class="meal" @click="editing = { kind: 'meal', item: m }">
                  <span class="name">{{ m.name }}</span>
                  <span class="kc num">{{ fmt(m.kcal) }} kcal</span>
                  <span class="mac num">
                    <span class="p">P <b>{{ fmt1(m.protein) }}</b> g</span>
                    <span class="g">G <b>{{ fmt1(m.carbs) }}</b> g</span>
                    <span class="l">L <b>{{ fmt1(m.fat) }}</b> g</span>
                  </span>
                  <span v-if="m.note" class="note">{{ m.note }}</span>
                </button>
              </UCard>
            </div>

            <div class="col">
              <UButton block size="lg" variant="soft" icon="i-iconoir-gym" @click="adding = 'activity'">Ajouter une activité</UButton>
              <UButton block variant="ghost" icon="i-iconoir-scale-frame-enlarge" @click="adding = 'weight'">Noter mon poids</UButton>
              <UEmpty v-if="!summary.activities.length" variant="soft" icon="i-iconoir-running" description="Aucune activité ce jour-là." class="hidden lg:flex" />
              <UCard v-else class="slot">
                <template #header>
                  <div class="flex items-baseline justify-between">
                    <h2 class="font-bold text-highlighted">Activité</h2>
                    <span v-if="summary.bonus.kcal > 0" class="text-sm text-muted num">bonus +{{ fmt(summary.bonus.kcal) }} kcal{{ summary.bonus.kcal >= 400 ? ' (plafond)' : '' }}</span>
                  </div>
                </template>
                <button v-for="a in summary.activities" :key="a.id" type="button" class="meal act" @click="editing = { kind: 'activity', item: a }">
                  <span class="name">{{ a.name }}</span>
                  <span class="kc num">−{{ fmt(a.kcal) }} kcal</span>
                  <span v-if="a.minutes" class="mac num">{{ fmt(a.minutes) }} min</span>
                  <span v-if="a.note" class="note">{{ a.note }}</span>
                </button>
              </UCard>
            </div>
          </div>

          <div class="area-week col">
            <DishList :dishes="dishes" @changed="load" @open="(d) => (dishOpen = d)" @eat="eatDish" @manage="router.push('/plats')" />
            <WeekChart :days="week" :selected="day" />
          </div>
        </div>
        <div v-else-if="!error" class="flex justify-center py-10"><UIcon name="i-iconoir-refresh" class="size-6 animate-spin text-muted" /></div>
      </template>

      <AddMealSheet v-if="adding === 'meal'" :day="day" :dishes="dishes" :dish="eating" @close="adding = null; eating = null" @saved="eating = null; onAdded()" />
      <AddActivitySheet v-if="adding === 'activity'" :day="day" @close="adding = null" @saved="onAdded" />
      <WeightSheet v-if="adding === 'weight'" :day="day" :kg="summary?.base_goals.weight_kg" @close="adding = null" @saved="onAdded" />
      <GoalsSheet v-if="adding === 'goals'" @close="adding = null" @saved="onAdded" @questionnaire="adding = null; router.push('/objectifs/questionnaire')" />
      <AccountSheet v-if="accountOpen" :user="user" @close="accountOpen = false" @logout="signedOut(true)" @goals="accountOpen = false; adding = 'goals'" @questionnaire="accountOpen = false; router.push('/objectifs/questionnaire')" />
      <DishSheet v-if="dishOpen !== undefined" :key="dishOpen?.id ?? 'new'" :dish="dishOpen" @close="dishOpen = undefined" @saved="dishOpen = undefined; load()" />
      <EditSheet v-if="editing" :key="editing.item.id" :editing="editing" @close="editing = null" @saved="onSaved" />
    </main>
  </UApp>
</template>
