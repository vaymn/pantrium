<script lang="ts">
// Phones show one chart at a time, picked with pills. The choice lives at module level so it
// survives leaving and coming back to the tab (unmounted by v-if), for the session only.
import { ref as sessionRef } from 'vue'
const metric = sessionRef('kcal')
// Recomputed goals the user put off ("Plus tard"), for the session.
const later = sessionRef(new Set<string>())
</script>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useMediaQuery } from '@vueuse/core'
import { useRoute, useRouter } from 'vue-router'
import { useLatestLoad } from '../composables/load'
import { changed } from '../composables/revision'
import { now } from '../composables/today'
import { api, type Answers, type DayTotal, type Estimate, type Expenditure, type GoalUpdate, type WeightPoint } from '../api'
import { useToast } from '@nuxt/ui/composables/useToast'
import TrendChart from '../charts/TrendChart.vue'
import MeasurementsCard from '../components/MeasurementsCard.vue'
import WeightSheet from '../sheets/WeightSheet.vue'
import { addDays, fmt, fmt1, parse } from '../format'
import BarChart from '../charts/BarChart.vue'
import type { TableColumn, TabsItem } from '@nuxt/ui'



// Desktop shows all four charts, phones one with a metric picker.
const wide = useMediaQuery('(min-width: 640px)')

// Period from the URL: /historique?periode=30 (anything else is 7 days).
const route = useRoute()
const router = useRouter()
const span = computed<7 | 30>(() => (route.query.periode === '30' ? 30 : 7))
const spans: TabsItem[] = [{ label: '7 jours', value: '7' }, { label: '30 jours', value: '30' }]
const spanTab = computed({ get: () => String(span.value), set: (v) => void router.push({ path: '/historique', query: { periode: v } }) })
const days = ref<DayTotal[]>([])
const showTable = ref(false)


// Weight (#124): weigh-ins of the period with their trend, and the expenditure they reveal.
const from = computed(() => addDays(now.value, -(span.value - 1)))
const weights = ref<WeightPoint[]>([])
const exp = ref<Expenditure | null>(null)
const weighing = ref(false)
const toast = useToast()
const { error } = useLatestLoad(() => api.range(from.value, now.value), (d) => (days.value = d), [span, now])
// Loaded on its own: the rest of the history stays usable when it fails, and a failure empties the
// card (never weigh-ins of another period, nor a stale proposal that could still be applied).
useLatestLoad(
  () => {
    const f = from.value
    return Promise.all([api.weights(f, now.value).catch(() => []), api.expenditure().catch(() => null)])
  },
  ([w, e]) => {
    weights.value = w
    exp.value = e
  },
  [span, now],
)
function weighed() {
  weighing.value = false
  changed()
}
const signed = (v: number) => (v > 0 ? '+' : '') + fmt(v)
// Goals recomputed with the trends (#193): "Plus tard" hides this very proposal for the session
// (a new one, e.g. after another weigh-in, shows again).
const updateKey = (u: GoalUpdate) => JSON.stringify([u.estimate.kcal, u.weight_kg, u.body_fat_pct])
const update = computed(() => {
  const u = exp.value?.update
  return u && !later.value.has(updateKey(u)) ? u : null
})
const updateTitle = computed(() => {
  const u = update.value
  if (!u) return ''
  const what = [u.weight_kg && `ton poids (${fmt1(u.weight_kg.after)} kg)`, u.body_fat_pct && `ta masse grasse (${fmt1(u.body_fat_pct.after)} %)`].filter(Boolean).join(' et ')
  return `Objectifs recalculés avec ${what} : ${fmt(u.estimate.kcal)} kcal (${u.kcal_change > 0 ? '+' : '−'}${fmt(Math.abs(u.kcal_change))})`
})

// Apply the proposed personal adjustment or recomputed goals: only on the user's click.
const applying = ref(false)
async function applyProposal(p: { answers: Answers; estimate: Estimate }) {
  applying.value = true
  try {
    // The proposal carries the answers it was computed from (adjustment, trends).
    const e = p.estimate
    await api.applyProfile({
      answers: p.answers,
      kcal: e.kcal,
      protein: e.protein,
      carbs: e.carbs,
      fat: e.fat,
    })
    toast.add({ title: `Objectif ajusté : ${fmt(e.kcal)} kcal`, icon: 'i-iconoir-check-circle', color: 'success' })
    changed()
  } catch (e) {
    toast.add({ title: e instanceof Error ? e.message : 'Échec, réessaie.', color: 'error', icon: 'i-iconoir-warning-circle' })
  } finally {
    applying.value = false
  }
}

// Averages over days with at least one meal logged (empty days are missing data, not fasting).
const logged = computed(() => days.value.filter((d) => d.kcal > 0))
const avg = (f: (d: DayTotal) => number, list = logged.value) => (list.length ? list.reduce((a, d) => a + f(d), 0) / list.length : 0)
const stats = computed(() => ({
  kcal: avg((d) => d.kcal),
  gap: avg((d) => d.kcal - d.goal_kcal),
  protein: avg((d) => d.protein),
  carbs: avg((d) => d.carbs),
  fat: avg((d) => d.fat),
  // Total over the period: an average over every day, empty ones included, read as nonsense.
  burned: days.value.reduce((a, d) => a + d.burned, 0),
}))

const series = (v: (d: DayTotal) => number, g: (d: DayTotal) => number) => days.value.map((d) => ({ day: d.day, value: v(d), goal: g(d) }))
const tiles = computed(() => [
  { label: 'Moyenne', value: fmt(stats.value.kcal), unit: 'kcal / jour noté' },
  { label: "Écart à l'objectif", value: (stats.value.gap > 0 ? '+' : '') + fmt(stats.value.gap), unit: 'kcal / jour noté' },
  { label: 'Jours notés', value: `${logged.value.length} / ${days.value.length}`, unit: '' },
  { label: 'Activité', value: fmt(stats.value.burned), unit: 'kcal dépensées au total' },
])
const charts = computed(() => [
  { key: 'kcal', title: 'Calories', unit: 'kcal', color: 'var(--accent)', bars: series((d) => d.kcal, (d) => d.goal_kcal) },
  { key: 'protein', title: 'Protéines', unit: 'g', color: 'var(--prot)', bars: series((d) => d.protein, (d) => d.goal_protein) },
  { key: 'carbs', title: 'Glucides', unit: 'g', color: 'var(--carb)', bars: series((d) => d.carbs, (d) => d.goal_carbs) },
  { key: 'fat', title: 'Lipides', unit: 'g', color: 'var(--fat)', bars: series((d) => d.fat, (d) => d.goal_fat) },
])
const metrics: TabsItem[] = [
  { label: 'Calories', value: 'kcal' },
  { label: 'Protéines', value: 'protein' },
  { label: 'Glucides', value: 'carbs' },
  { label: 'Lipides', value: 'fat' },
]
const current = computed(() => charts.value.find((c) => c.key === metric.value) ?? charts.value[0]!)
const rows = computed(() => [...days.value].reverse())
const columns: TableColumn<DayTotal>[] = [
  { accessorKey: 'day', header: 'Jour', cell: ({ row }) => short(row.original.day) },
  { accessorKey: 'kcal', header: 'kcal', cell: ({ row }) => fmt(row.original.kcal) },
  { accessorKey: 'goal_kcal', header: 'Objectif', cell: ({ row }) => fmt(row.original.goal_kcal) },
  { accessorKey: 'protein', header: 'Prot. g', cell: ({ row }) => fmt1(row.original.protein) },
  { accessorKey: 'carbs', header: 'Gluc. g', cell: ({ row }) => fmt1(row.original.carbs) },
  { accessorKey: 'fat', header: 'Lip. g', cell: ({ row }) => fmt1(row.original.fat) },
  { accessorKey: 'burned', header: 'Activité', cell: ({ row }) => fmt(row.original.burned) },
]
const short = (d: string) => parse(d).toLocaleDateString('fr-FR', { weekday: 'short', day: 'numeric', month: 'short' })
</script>

<template>
  <section class="flex flex-col gap-4">
    <div class="flex items-center justify-between gap-3">
      <UTabs v-model="spanTab" :items="spans" :content="false" variant="pill" size="md" role="group" aria-label="Période" :ui="{ indicator: 'hidden', trigger: 'grow-0 px-4 rounded-full data-[state=active]:bg-primary data-[state=active]:text-inverted' }" />
      <UButton variant="ghost" :icon="showTable ? 'i-iconoir-stats-report' : 'i-iconoir-table'" @click="showTable = !showTable">{{ showTable ? 'Graphiques' : 'Tableau' }}</UButton>
    </div>
    <UAlert v-if="error" color="error" variant="soft" :title="error" />

    <div class="tiles four">
      <UCard v-for="t in tiles" :key="t.label" :ui="{ body: 'p-3 sm:p-4' }">
        <div class="text-sm text-muted">{{ t.label }}</div>
        <div class="text-2xl font-extrabold text-highlighted num">{{ t.value }}</div>
        <div class="text-xs text-muted">{{ t.unit }}</div>
      </UCard>
    </div>
    <p class="macro-avg text-sm text-muted num">
      <span class="whitespace-nowrap"><span class="dot" style="background: var(--prot)" aria-hidden="true" /> <b class="text-highlighted"><span aria-hidden="true">P</span><span class="sr-only">protéines</span> {{ fmt1(stats.protein) }} g</b></span> · <span class="whitespace-nowrap"><span class="dot" style="background: var(--carb)" aria-hidden="true" /> <b class="text-highlighted"><span aria-hidden="true">G</span><span class="sr-only">glucides</span> {{ fmt1(stats.carbs) }} g</b></span> ·
      <span class="whitespace-nowrap"><span class="dot" style="background: var(--fat)" aria-hidden="true" /> <b class="text-highlighted"><span aria-hidden="true">L</span><span class="sr-only">lipides</span> {{ fmt1(stats.fat) }} g</b></span> par jour noté
    </p>

    <template v-if="!showTable && wide">
      <UCard><BarChart :title="charts[0]!.title" :unit="charts[0]!.unit" :color="charts[0]!.color" :bars="charts[0]!.bars" /></UCard>
      <div class="charts3">
        <UCard v-for="c in charts.slice(1)" :key="c.key"><BarChart :title="c.title" :unit="c.unit" :color="c.color" :bars="c.bars" /></UCard>
      </div>
    </template>
    <template v-else-if="!showTable">
      <UTabs v-model="metric" :items="metrics" :content="false" variant="pill" size="sm" role="group" aria-label="Mesure" :ui="{ list: 'flex-wrap', indicator: 'hidden', trigger: 'grow-0 px-3 rounded-full data-[state=active]:bg-primary data-[state=active]:text-inverted' }" />
      <UCard><BarChart :key="current.key" :title="current.title" :unit="current.unit" :color="current.color" :bars="current.bars" /></UCard>
    </template>
    <template v-if="!showTable">
      <p class="text-sm text-muted">Trait pointillé : objectif du jour, ajusté par le bonus d'activité. Survole ou touche un jour pour le détail.</p>
    </template>

    <UCard v-else :ui="{ body: 'p-0 sm:p-0' }">
      <UTable :data="rows" :columns="columns" class="num" />
    </UCard>

    <div class="weightgrid">
      <UCard>
        <TrendChart
          v-if="weights.length"
          :points="weights.map((w) => ({ day: w.day, value: w.kg, trend: w.trend, note: w.note }))"
          :from="from"
          :to="now"
          title="Poids"
          unit="kg"
          dot="pesée"
          trend-label="tendance sur 7 jours"
        />
        <template v-else>
          <p class="font-bold text-highlighted">Poids</p>
          <p class="mt-1 text-sm text-muted">Aucune pesée sur la période.</p>
        </template>
        <UButton class="mt-3" variant="soft" icon="i-iconoir-plus" @click="weighing = true">Noter mon poids</UButton>
      </UCard>

      <UCard v-if="exp" class="expenditure">
        <p class="font-bold text-highlighted">Dépense réelle</p>
        <template v-if="exp.ready">
          <p class="mt-1 text-2xl font-extrabold text-highlighted num">{{ fmt(exp.observed!) }} <span class="text-base font-semibold">kcal / jour</span></p>
          <p class="text-sm text-muted num">
            D'après {{ exp.weigh_ins }} pesées et {{ exp.logged_days }} jours de repas notés : {{ fmt(exp.intake!) }} kcal mangées en moyenne,
            poids {{ exp.slope_kg_week! > 0 ? '+' : '' }}{{ fmt1(exp.slope_kg_week!) }} kg / semaine.
          </p>
          <p v-if="exp.expected !== null" class="mt-2 text-sm num">
            Estimation du questionnaire : <b>{{ fmt(exp.expected) }} kcal</b> (écart {{ signed(exp.gap!) }} kcal / jour).
          </p>
          <UAlert
            v-if="exp.proposal"
            class="mt-3"
            color="primary"
            variant="soft"
            icon="i-iconoir-light-bulb"
            :title="`Ajuster ton objectif à ${fmt(exp.proposal.estimate.kcal)} kcal ?`"
            :description="`Ajustement personnel ${exp.proposal.adjust_pct > 0 ? '+' : ''}${exp.proposal.adjust_pct} % (un pas de 5 % à la fois, pour lisser). Rien ne change sans ton accord.`"
            :actions="[{ label: 'Appliquer', loading: applying, onClick: () => applyProposal(exp!.proposal!) }]"
          />
          <p v-else-if="exp.expected !== null" class="mt-2 text-sm text-muted">L'estimation colle à ce que tu dépenses vraiment : rien à ajuster.</p>
          <p v-else class="mt-2 text-sm text-muted">Remplis le questionnaire pour comparer avec l'estimation.</p>
        </template>
        <p v-else class="mt-1 text-sm text-muted">{{ exp.missing }}</p>
        <UAlert
          v-if="update"
          class="mt-3"
          color="primary"
          variant="soft"
          icon="i-iconoir-refresh"
          data-testid="goal-update"
          :title="updateTitle"
          description="Tes réponses au questionnaire, avec tes dernières tendances. Rien ne change sans ton accord."
          :actions="[
            { label: 'Appliquer', loading: applying, onClick: () => applyProposal(update!) },
            { label: 'Plus tard', color: 'neutral', variant: 'ghost', onClick: () => later.add(updateKey(update!)) },
          ]"
        />
      </UCard>
    </div>

    <MeasurementsCard :from="from" :to="now" />

    <WeightSheet v-if="weighing" :day="now" :kg="exp?.trend_kg" @close="weighing = false" @saved="weighed" />
  </section>
</template>
