<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { api, setUnauthorizedHandler, type DaySummary, type DayTotal, type Dish, type User } from './api'
import AccountSheet from './components/AccountSheet.vue'
import AddActivitySheet from './components/AddActivitySheet.vue'
import AddMealSheet from './components/AddMealSheet.vue'
import GoalsSheet from './components/GoalsSheet.vue'
import HistoryView from './components/HistoryView.vue'
import RecipesView from './components/RecipesView.vue'
import LoginView from './components/LoginView.vue'
import DishList from './components/DishList.vue'
import DishSheet from './components/DishSheet.vue'
import EditSheet, { type Editing } from './components/EditSheet.vue'
import SummaryCard from './components/SummaryCard.vue'
import WeekChart from './components/WeekChart.vue'
import { SLOTS, addDays, parse, r0, r1, today } from './format'

// `now` is today's date, kept current so the view follows midnight.
const now = ref(today())
const day = ref(now.value)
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
const view = ref<'day' | 'history' | 'recipes'>('day')
// Bumped after every save so the history view reloads too.
const revision = ref(0)
// Which creation sheet is open.
const adding = ref<'meal' | 'activity' | 'goals' | null>(null)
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

watch(day, load)
// Logged out (or session expired): drop everything shown for the previous user.
function signedOut() {
  user.value = null
  accountOpen.value = false
  dishOpen.value = undefined
  editing.value = null
  adding.value = null
  view.value = 'day'
  summary.value = null
  week.value = []
  dishes.value = []
}
setUnauthorizedHandler(signedOut)
onMounted(async () => {
  try {
    user.value = await api.me()
    load()
  } catch {
    user.value = null
  }
})
function onLogged(u: User) {
  user.value = u
  error.value = ''
  load()
}
// The agent logs entries through MCP: refresh when the tab comes back.
// If the date changed while the tab was open, follow it when the user was on "today".
function tick() {
  const t = today()
  if (t === now.value) return false
  const wasToday = day.value === now.value
  now.value = t
  if (wasToday) day.value = t // the watcher reloads
  return wasToday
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

function onSaved() {
  editing.value = null
  load()
}
</script>

<template>
  <main v-if="user === null"><LoginView @logged="onLogged" /></main>
  <main v-else-if="user">
    <nav class="topbar">
      <div class="segmented" role="group" aria-label="Vue">
        <button type="button" :aria-pressed="view === 'day'" @click="view = 'day'">Jour</button>
        <button type="button" :aria-pressed="view === 'history'" @click="view = 'history'">Historique</button>
        <button type="button" :aria-pressed="view === 'recipes'" @click="view = 'recipes'">Recettes</button>
      </div>
      <div class="topbar-actions">
        <button type="button" class="linkbtn" @click="adding = 'goals'">Objectifs</button>
        <button class="iconbtn" aria-label="Compte et accès MCP" @click="accountOpen = true">☰</button>
      </div>
    </nav>

    <HistoryView v-if="view === 'history'" :today="now" :revision="revision" />
    <RecipesView v-else-if="view === 'recipes'" @cooked="load" />

    <template v-else>
    <div class="daybar">
      <button class="iconbtn" aria-label="Jour précédent" @click="day = addDays(day, -1)">‹</button>
      <h1>{{ title }}<small>{{ subtitle }}</small></h1>
      <button class="iconbtn" aria-label="Jour suivant" :disabled="day >= now" @click="day = addDays(day, 1)">›</button>
    </div>

    <p v-if="error" class="notice">{{ error }}</p>

    <div v-if="summary" class="layout">
      <SummaryCard class="area-summary" :s="summary" />

      <div class="area-entries">
      <div class="col">
      <button type="button" class="addline" @click="adding = 'meal'">+ Ajouter un repas</button>
      <div v-if="!summary.meals.length" class="empty">Aucun repas noté ce jour-là.</div>
      <section v-for="g in groups" :key="g.slot" class="slot">
        <div class="slot-head"><h2>{{ g.label }}</h2><span class="num">{{ r0(g.kcal) }} kcal</span></div>
        <button v-for="m in g.meals" :key="m.id" type="button" class="meal" @click="editing = { kind: 'meal', item: m }">
          <span class="name">{{ m.name }}</span>
          <span class="kc num">{{ r0(m.kcal) }} kcal</span>
          <span class="mac num">
            <span class="p">P <b>{{ r1(m.protein) }}</b> g</span>
            <span class="g">G <b>{{ r1(m.carbs) }}</b> g</span>
            <span class="l">L <b>{{ r1(m.fat) }}</b> g</span>
          </span>
          <span v-if="m.note" class="note">{{ m.note }}</span>
        </button>
      </section>
      </div>

      <div class="col">
      <button type="button" class="addline" @click="adding = 'activity'">+ Ajouter une activité</button>
      <div v-if="!summary.activities.length" class="empty desktop-only">Aucune activité ce jour-là.</div>
      <section v-if="summary.activities.length" class="slot">
        <div class="slot-head">
          <h2>Activité</h2>
          <span v-if="summary.bonus.kcal > 0" class="num">bonus +{{ r0(summary.bonus.kcal) }} kcal{{ summary.bonus.kcal >= 400 ? ' (plafond)' : '' }}</span>
        </div>
        <button v-for="a in summary.activities" :key="a.id" type="button" class="meal act" @click="editing = { kind: 'activity', item: a }">
          <span class="name">{{ a.name }}</span>
          <span class="kc num">−{{ r0(a.kcal) }} kcal</span>
          <span v-if="a.minutes" class="mac num">{{ r0(a.minutes) }} min</span>
          <span v-if="a.note" class="note">{{ a.note }}</span>
        </button>
      </section>
      </div>
      </div>

      <div class="area-week col">
        <WeekChart :days="week" :selected="day" />
        <DishList :dishes="dishes" :day="day" @changed="load" @open="(d) => (dishOpen = d)" />
      </div>
    </div>
    <div v-else-if="!error" class="empty">Chargement…</div>
    </template>

    <AddMealSheet v-if="adding === 'meal'" :day="day" :dishes="dishes" @close="adding = null" @saved="onAdded" />
    <AddActivitySheet v-if="adding === 'activity'" :day="day" @close="adding = null" @saved="onAdded" />
    <GoalsSheet v-if="adding === 'goals'" @close="adding = null" @saved="onAdded" />

    <AccountSheet v-if="accountOpen" :user="user" @close="accountOpen = false" @logout="signedOut" @goals="accountOpen = false; adding = 'goals'" />
    <DishSheet v-if="dishOpen !== undefined" :key="dishOpen?.id ?? 'new'" :dish="dishOpen" @close="dishOpen = undefined" @saved="dishOpen = undefined; load()" />
    <EditSheet v-if="editing" :key="editing.item.id" :editing="editing" @close="editing = null" @saved="onSaved" />
  </main>
</template>
