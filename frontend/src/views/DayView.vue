<script lang="ts">
import type { DaySummary as Summary, DayTotal as Total, Dish as D } from '../api'
// Kept across visits (the view unmounts on other tabs): coming back shows the last data while it
// reloads, instead of a spinner. Tied to the user, so another account never sees it.
const cache: { user?: string; day?: string; summary?: Summary; week?: Total[]; dishes?: D[] } = {}
</script>

<script setup lang="ts">
// The day view: totals against the goals, meals by slot, activities, dishes to eat from and the
// week chart. `/jour` follows today across midnight, `/jour/<date>` stays on that day.
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { api, type DaySummary, type DayTotal, type Dish } from '../api'
import WeekChart from '../charts/WeekChart.vue'
import DishList from '../components/DishList.vue'
import SummaryCard from '../components/SummaryCard.vue'
import { changed, revision } from '../composables/revision'
import { user } from '../composables/session'
import { useSheet } from '../composables/sheets'
import { now } from '../composables/today'
import { addDays, fmt, fmt1, longDate, parse, SLOTS } from '../format'
import AddActivitySheet from '../sheets/AddActivitySheet.vue'
import AddMealSheet from '../sheets/AddMealSheet.vue'
import DishSheet from '../sheets/DishSheet.vue'
import EditSheet, { type Editing } from '../sheets/EditSheet.vue'
import WeightSheet from '../sheets/WeightSheet.vue'

const route = useRoute()
const router = useRouter()
const day = computed(() => (route.params.date ? String(route.params.date) : now.value))
function setDay(d: string) {
  router.push(d >= now.value ? '/jour' : `/jour/${d}`)
}

const mine = cache.user === user.value?.id
const fresh = mine && cache.day === day.value
const summary = ref<DaySummary | null>((fresh && cache.summary) || null)
const week = ref<DayTotal[]>((fresh && cache.week) || [])
const dishes = ref<Dish[]>((mine && cache.dishes) || [])
const error = ref('')

async function load() {
  const d = day.value
  try {
    const [s, w, ds] = await Promise.all([api.day(d), api.range(addDays(d, -6), d), api.dishes()])
    if (d !== day.value) return
    summary.value = s
    week.value = w
    dishes.value = ds
    Object.assign(cache, { user: user.value?.id, day: d, summary: s, week: w, dishes: ds })
    error.value = ''
  } catch {
    if (d === day.value) error.value = "Impossible de joindre l'API."
  }
}
// A new day, or a save anywhere (or the tab coming back: entries may come from the agent).
watch([day, revision], load, { immediate: true })

const title = computed(() => {
  const t = now.value
  const label = day.value === t ? "Aujourd'hui" : day.value === addDays(t, -1) ? 'Hier' : parse(day.value).toLocaleDateString('fr-FR', { weekday: 'long' })
  return label.charAt(0).toUpperCase() + label.slice(1)
})
const groups = computed(() =>
  SLOTS.map(([slot, label]) => ({
    slot,
    label,
    meals: summary.value?.meals.filter((m) => m.slot === slot) ?? [],
    kcal: summary.value?.slots.find((s) => s.slot === slot)?.kcal ?? 0,
  })).filter((g) => g.meals.length),
)

// Onboarding banner: shown while the questionnaire was never answered nor put off.
const offerOnboarding = ref(false)
onMounted(async () => {
  try {
    const p = await api.profile()
    offerOnboarding.value = !p.answers && !p.dismissed
  } catch {
    offerOnboarding.value = false
  }
})
async function dismissOnboarding() {
  offerOnboarding.value = false
  try {
    await api.dismissProfile()
  } catch {
    // Shown again on the next visit: harmless.
  }
}

// Sheets. `eating` = dish preselected in the add-meal form (Manger in the dish list).
const adding = useSheet<'meal' | 'activity' | 'weight' | null>(null)
const eating = useSheet<Dish | null>(null)
const editing = useSheet<Editing | null>(null)
// undefined = closed, null = new dish
const dishOpen = useSheet<Dish | null | undefined>(undefined)
function addMeal(d: Dish | null) {
  eating.value = d
  adding.value = 'meal'
}
function saved() {
  adding.value = null
  eating.value = null
  editing.value = null
  dishOpen.value = undefined
  changed()
}
</script>

<template>
  <div class="flex items-center justify-between gap-2 mx-auto w-full max-w-lg">
    <UButton variant="soft" color="neutral" icon="i-iconoir-nav-arrow-left" aria-label="Jour précédent" @click="setDay(addDays(day, -1))" />
    <div class="text-center">
      <h1 class="text-xl font-bold text-highlighted">{{ title }}</h1>
      <p class="text-sm text-muted">{{ longDate(day) }}</p>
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
        <UButton block size="lg" icon="i-iconoir-plus" @click="addMeal(null)">Ajouter un repas</UButton>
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
      <DishList :dishes="dishes" @changed="changed" @open="(d) => (dishOpen = d)" @eat="addMeal" @manage="router.push('/plats')" />
      <WeekChart :days="week" :selected="day" />
    </div>
  </div>
  <div v-else-if="!error" class="flex justify-center py-10"><UIcon name="i-iconoir-refresh" class="size-6 animate-spin text-muted" /></div>

  <AddMealSheet v-if="adding === 'meal'" :day="day" :dishes="dishes" :dish="eating" @close="adding = null; eating = null" @saved="saved" />
  <AddActivitySheet v-if="adding === 'activity'" :day="day" @close="adding = null" @saved="saved" />
  <WeightSheet v-if="adding === 'weight'" :day="day" :kg="summary?.base_goals.weight_kg" @close="adding = null" @saved="saved" />
  <DishSheet v-if="dishOpen !== undefined" :key="dishOpen?.id ?? 'new'" :dish="dishOpen" @close="dishOpen = undefined" @saved="saved" />
  <EditSheet v-if="editing" :key="editing.item.id" :editing="editing" @close="editing = null" @saved="saved" />
</template>
