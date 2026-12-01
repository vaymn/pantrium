<script setup lang="ts">
// Month grid (Monday first). Each day shows intake vs that day's adjusted goal, macros and activity.
// Desktop: a click opens the day. Phone: a click selects the day and its detail shows below the grid.
import { useMediaQuery } from '@vueuse/core'
import { useRoute, useRouter } from 'vue-router'
import { computed, ref, watch } from 'vue'
import { revision } from '../composables/revision'
import { now } from '../composables/today'
import { api, type DayTotal } from '../api'
import { fmt, fmt1, iso, parse } from '../format'

// Opens that day in the day view (`/jour` for today, which follows midnight).
function openDay(d: string) {
  router.push(d >= now.value ? '/jour' : `/jour/${d}`)
}

const wide = useMediaQuery('(min-width: 640px)')
// YYYY-MM from the URL (/calendrier/2026-11); /calendrier is the current month, across midnight too.
const route = useRoute()
const router = useRouter()
const month = computed({
  get: () => (route.params.month ? String(route.params.month) : now.value.slice(0, 7)),
  set: (m: string) => void router.push(m === now.value.slice(0, 7) ? '/calendrier' : `/calendrier/${m}`),
})
const days = ref<DayTotal[]>([])
const error = ref('')
const selected = ref<string | null>(null)

const first = computed(() => parse(`${month.value}-01`))
const last = computed(() => new Date(first.value.getFullYear(), first.value.getMonth() + 1, 0))
const title = computed(() => {
  const t = first.value.toLocaleDateString('fr-FR', { month: 'long', year: 'numeric' })
  return t.charAt(0).toUpperCase() + t.slice(1)
})
const isCurrentMonth = computed(() => month.value === now.value.slice(0, 7))

function shift(n: number) {
  const d = new Date(first.value.getFullYear(), first.value.getMonth() + n, 1)
  month.value = iso(d).slice(0, 7)
}

let latest = 0
async function load() {
  const req = ++latest
  try {
    const d = await api.range(iso(first.value), iso(last.value))
    if (req !== latest) return
    days.value = d
    error.value = ''
  } catch (e) {
    if (req === latest) error.value = e instanceof Error ? e.message : 'Échec du chargement.'
  }
}
watch([month, revision], load, { immediate: true })
watch(month, () => (selected.value = null))
// Selection only exists on phones.
watch(wide, () => (selected.value = null))

type State = 'empty' | 'future' | 'under' | 'target' | 'over'
interface Cell { day: string; date: number; total: DayTotal | null; state: State }

function stateOf(t: DayTotal | undefined, day: string): State {
  if (day > now.value) return 'future'
  if (!t || t.kcal <= 0 || t.goal_kcal <= 0) return 'empty'
  const ratio = t.kcal / t.goal_kcal
  return ratio < 0.95 ? 'under' : ratio > 1.05 ? 'over' : 'target'
}

// Weeks of 7 cells; null cells pad the first and last week.
const weeks = computed(() => {
  const byDay = new Map(days.value.map((d) => [d.day, d]))
  const cells: (Cell | null)[] = []
  const lead = (first.value.getDay() + 6) % 7 // Monday = 0
  for (let i = 0; i < lead; i++) cells.push(null)
  for (let n = 1; n <= last.value.getDate(); n++) {
    const day = `${month.value}-${String(n).padStart(2, '0')}`
    const t = byDay.get(day)
    // Keep the day's totals when something was logged: meals, or only an activity.
    cells.push({ day, date: n, total: t && (t.kcal > 0 || t.activity_count > 0) ? t : null, state: stateOf(t, day) })
  }
  while (cells.length % 7) cells.push(null)
  const out: (Cell | null)[][] = []
  for (let i = 0; i < cells.length; i += 7) out.push(cells.slice(i, i + 7))
  return out
})

const STATE_LABEL: Record<State, string> = {
  empty: 'rien de noté', future: 'à venir', under: 'sous l’objectif', target: 'dans la cible', over: 'au-dessus de l’objectif',
}
const STATE_COLOR: Record<State, string> = {
  empty: 'var(--ui-border-accented)', future: 'transparent', under: 'var(--ui-info)', target: 'var(--ui-success)', over: 'var(--ui-error)',
}
const long = (d: string) => parse(d).toLocaleDateString('fr-FR', { weekday: 'long', day: 'numeric', month: 'long' })
function label(c: Cell) {
  const t = c.total
  if (!t) return `${long(c.day)} : ${STATE_LABEL[c.state]}`
  if (t.kcal <= 0) return `${long(c.day)} : aucun repas noté, ${t.activity_count} activité(s), ${fmt(t.burned)} kcal dépensées`
  const act = t.activity_count ? `, ${t.activity_count} activité(s), ${fmt(t.burned)} kcal dépensées` : ''
  return `${long(c.day)} : ${fmt(t.kcal)} kcal sur ${fmt(t.goal_kcal)}, ${STATE_LABEL[c.state]}; protéines ${fmt(t.protein)} g, glucides ${fmt(t.carbs)} g, lipides ${fmt(t.fat)} g${act}`
}
const pct = (v: number, goal: number) => `${Math.min(100, goal > 0 ? (v / goal) * 100 : 0)}%`

function onCell(c: Cell) {
  if (c.state === 'future') return
  if (wide.value) openDay(c.day)
  else selected.value = selected.value === c.day ? null : c.day
}
const detail = computed(() => {
  if (!selected.value) return null
  for (const w of weeks.value) for (const c of w) if (c?.day === selected.value) return c
  return null
})

// Month summary over days with something logged (empty days are missing data).
const summary = computed(() => {
  const logged = days.value.filter((d) => d.kcal > 0)
  const avg = (f: (d: DayTotal) => number) => (logged.length ? logged.reduce((a, d) => a + f(d), 0) / logged.length : 0)
  return {
    logged: logged.length,
    elapsed: days.value.filter((d) => d.day <= now.value).length,
    kcal: avg((d) => d.kcal),
    gap: avg((d) => d.kcal - d.goal_kcal),
    burned: days.value.reduce((a, d) => a + d.burned, 0),
  }
})
const WEEKDAYS = ['lun', 'mar', 'mer', 'jeu', 'ven', 'sam', 'dim']
</script>

<template>
  <section class="flex flex-col gap-4">
    <div class="flex items-center justify-between gap-2">
      <UButton variant="soft" color="neutral" icon="i-iconoir-nav-arrow-left" aria-label="Mois précédent" @click="shift(-1)" />
      <div class="flex items-center gap-2">
        <h2 class="text-xl font-bold text-highlighted">{{ title }}</h2>
        <UButton v-if="!isCurrentMonth" size="xs" variant="soft" @click="month = now.slice(0, 7)">Ce mois-ci</UButton>
      </div>
      <UButton variant="soft" color="neutral" icon="i-iconoir-nav-arrow-right" aria-label="Mois suivant" :disabled="isCurrentMonth" @click="shift(1)" />
    </div>
    <UAlert v-if="error" color="error" variant="soft" :title="error" />

    <UCard :ui="{ body: 'p-2 sm:p-4' }">
      <div class="cal-grid">
        <div v-for="w in WEEKDAYS" :key="w" class="cal-head" aria-hidden="true">{{ w }}</div>
        <template v-for="(week, wi) in weeks" :key="wi">
          <template v-for="(c, ci) in week" :key="c?.day ?? `pad-${wi}-${ci}`">
            <div v-if="!c" class="cal-pad" aria-hidden="true" />
            <button
              v-else
              type="button"
              class="cal-cell"
              :class="[`is-${c.state}`, { 'is-today': c.day === now, 'is-selected': c.day === selected }]"
              :aria-label="label(c)"
              :aria-pressed="!wide ? c.day === selected : undefined"
              :disabled="c.state === 'future'"
              @click="onCell(c)"
            >
              <span class="cal-date num">{{ c.date }}</span>
              <template v-if="c.total && c.total.kcal > 0">
                <span class="cal-kcal num"><i class="cal-dot" :style="{ background: STATE_COLOR[c.state] }" />{{ fmt(c.total.kcal) }}</span>
                <span class="cal-goal num">/ {{ fmt(c.total.goal_kcal) }}</span>
                <span class="cal-macros" aria-hidden="true">
                  <span class="bar"><i :style="{ width: pct(c.total.protein, c.total.goal_protein), background: 'var(--prot)' }" /></span>
                  <span class="bar"><i :style="{ width: pct(c.total.carbs, c.total.goal_carbs), background: 'var(--carb)' }" /></span>
                  <span class="bar"><i :style="{ width: pct(c.total.fat, c.total.goal_fat), background: 'var(--fat)' }" /></span>
                </span>
              </template>
              <span v-if="c.total?.activity_count" class="cal-act num"><UIcon name="i-iconoir-running" class="size-3.5" />{{ fmt(c.total.burned) }}</span>
            </button>
          </template>
        </template>
      </div>
      <div class="mt-3 flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted">
        <span v-for="s in (['under', 'target', 'over'] as const)" :key="s"><i class="cal-dot" :style="{ background: STATE_COLOR[s] }" />{{ STATE_LABEL[s] }}</span>
        <!-- Macro bars are only drawn in the cells on wider screens. -->
        <span class="cal-legend-macros hidden sm:inline"><span class="macro-dot" style="background: var(--prot)" />P <span class="macro-dot ml-2" style="background: var(--carb)" />G <span class="macro-dot ml-2" style="background: var(--fat)" />L</span>
      </div>
    </UCard>

    <UCard v-if="detail && !wide" class="cal-detail">
      <div class="flex items-baseline justify-between gap-2">
        <h3 class="font-bold text-highlighted">{{ long(detail.day) }}</h3>
        <span class="text-sm text-muted">{{ STATE_LABEL[detail.state] }}</span>
      </div>
      <template v-if="detail.total">
        <p v-if="detail.total.kcal > 0" class="mt-1 num"><b class="text-lg text-highlighted">{{ fmt(detail.total.kcal) }}</b> <span class="text-muted">/ {{ fmt(detail.total.goal_kcal) }} kcal</span></p>
        <p v-if="detail.total.kcal > 0" class="text-sm text-muted num">P {{ fmt1(detail.total.protein) }} g · G {{ fmt1(detail.total.carbs) }} g · L {{ fmt1(detail.total.fat) }} g</p>
        <p v-if="detail.total.activity_count" class="text-sm text-muted num">{{ detail.total.activity_count }} activité(s), {{ fmt(detail.total.burned) }} kcal dépensées</p>
      </template>
      <UButton class="mt-3" block variant="soft" icon="i-iconoir-calendar" @click="openDay(detail.day)">Ouvrir la journée</UButton>
    </UCard>

    <div class="tiles">
      <UCard :ui="{ body: 'p-3 sm:p-4' }"><div class="text-sm text-muted">Jours notés</div><div class="text-2xl font-extrabold text-highlighted num">{{ summary.logged }} / {{ summary.elapsed }}</div></UCard>
      <UCard :ui="{ body: 'p-3 sm:p-4' }"><div class="text-sm text-muted">Moyenne</div><div class="text-2xl font-extrabold text-highlighted num">{{ fmt(summary.kcal) }}</div><div class="text-xs text-muted">kcal / jour noté</div></UCard>
      <UCard :ui="{ body: 'p-3 sm:p-4' }"><div class="text-sm text-muted">Écart à l'objectif</div><div class="text-2xl font-extrabold text-highlighted num">{{ summary.gap > 0 ? '+' : '' }}{{ fmt(summary.gap) }}</div><div class="text-xs text-muted">kcal / jour noté</div></UCard>
      <UCard :ui="{ body: 'p-3 sm:p-4' }"><div class="text-sm text-muted">Activité</div><div class="text-2xl font-extrabold text-highlighted num">{{ fmt(summary.burned) }}</div><div class="text-xs text-muted">kcal dépensées ce mois</div></UCard>
    </div>
  </section>
</template>
