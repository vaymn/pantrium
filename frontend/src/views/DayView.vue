<script lang="ts">
import type { DaySummary as Summary, DayTotal as Total, Dish as D } from '../api'
// Kept across visits (the view unmounts on other tabs): coming back shows the last data while it
// reloads, instead of a spinner. Tied to the user, so another account never sees it.
const cache: { user?: string; day?: string; summary?: Summary; week?: Total[]; dishes?: D[] } = {}
</script>

<script setup lang="ts">
// The day view: totals against the goals, meals by slot, activities, dishes to eat from and the
// week chart. `/jour` follows today across midnight, `/jour/<date>` stays on that day.
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { api, type DaySummary, type DayTotal, type Dish } from '../api'
import WeekChart from '../charts/WeekChart.vue'
import DishList from '../components/DishList.vue'
import SummaryCard from '../components/SummaryCard.vue'
import { useToast } from '@nuxt/ui/composables/useToast'
import { useLatestLoad } from '../composables/load'
import { changed } from '../composables/revision'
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
// A new day, or a save anywhere (or the tab coming back: entries may come from the agent).
// Only the latest response is shown (and cached), even when two saves follow each other.
const { error } = useLatestLoad(
  () => {
    const d = day.value
    return Promise.all([api.day(d), api.range(addDays(d, -6), d), api.dishes(), d] as const)
  },
  ([s, w, ds, d]) => {
    summary.value = s
    week.value = w
    dishes.value = ds
    Object.assign(cache, { user: user.value?.id, day: d, summary: s, week: w, dishes: ds })
  },
  [day],
)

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
const toast = useToast()
// Goals adjusted automatically (#194): told until "OK" or undone.
const adjusted = computed(() => summary.value?.goals_adjusted ?? null)
const adjustedTitle = computed(() => {
  const a = adjusted.value
  if (!a) return ''
  const diff = a.goals_after.kcal - a.goals_before.kcal
  return `Objectifs ajustés : ${fmt(a.goals_after.kcal)} kcal (${diff > 0 ? '+' : '−'}${fmt(Math.abs(diff))})`
})
const adjustedWith = computed(() => {
  const a = adjusted.value
  if (!a) return ''
  const what = [a.weight_kg !== null && `poids ${fmt1(a.weight_kg)} kg`, a.body_fat_pct !== null && `masse grasse ${fmt1(a.body_fat_pct)} %`].filter(Boolean).join(', ')
  return `Recalculés avec tes tendances (${what}), comme tu l'as demandé. Tu peux annuler.`
})
const adjusting = ref(false)
async function onAdjusted(undo: boolean) {
  const a = adjusted.value
  if (!a) return
  adjusting.value = true
  try {
    if (undo) await api.undoAdjustment(a.id)
    else await api.seenAdjustment(a.id)
    if (undo) toast.add({ title: 'Objectifs précédents remis', icon: 'i-iconoir-undo', color: 'success' })
    changed()
  } catch (e) {
    toast.add({ title: e instanceof Error ? e.message : 'Échec, réessaie.', color: 'error', icon: 'i-iconoir-warning-circle' })
  } finally {
    adjusting.value = false
  }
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

  <UAlert
    v-if="adjusted"
    color="primary"
    variant="soft"
    icon="i-iconoir-refresh"
    data-testid="goals-adjusted"
    :title="adjustedTitle"
    :description="adjustedWith"
    :actions="[
      { label: 'OK', loading: adjusting, onClick: () => onAdjusted(false) },
      { label: 'Annuler', color: 'neutral', variant: 'ghost', loading: adjusting, onClick: () => onAdjusted(true) },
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
