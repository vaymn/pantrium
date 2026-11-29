<script lang="ts">
// Phones show one chart at a time, picked with pills. The choice lives at module level so it
// survives leaving and coming back to the tab (unmounted by v-if), for the session only.
import { ref as sessionRef } from 'vue'
const metric = sessionRef('kcal')
</script>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useMediaQuery } from '@vueuse/core'
import { useRoute, useRouter } from 'vue-router'
import { api, type DayTotal, type Expenditure, type WeightPoint } from '../api'
import { useToast } from '@nuxt/ui/composables/useToast'
import WeightChart from './WeightChart.vue'
import WeightSheet from './WeightSheet.vue'
import { addDays, fmt, fmt1, parse } from '../format'
import BarChart from './BarChart.vue'
import type { TableColumn, TabsItem } from '@nuxt/ui'


// `revision` changes whenever data was saved elsewhere (goals, meals...): reload then.
const props = defineProps<{ today: string; revision: number }>()

// Desktop shows all four charts, phones one with a metric picker.
const wide = useMediaQuery('(min-width: 640px)')

// Period from the URL: /historique?periode=30 (anything else is 7 days).
const route = useRoute()
const router = useRouter()
const span = computed<7 | 30>(() => (route.query.periode === '30' ? 30 : 7))
const spans: TabsItem[] = [{ label: '7 jours', value: '7' }, { label: '30 jours', value: '30' }]
const spanTab = computed({ get: () => String(span.value), set: (v) => void router.push({ path: '/historique', query: { periode: v } }) })
const days = ref<DayTotal[]>([])
const error = ref('')
const showTable = ref(false)

let latest = 0
async function load() {
  // Ignore responses overtaken by a newer request (e.g. 30 → 7 days while loading).
  const req = ++latest
  try {
    const d = await api.range(addDays(props.today, -(span.value - 1)), props.today)
    if (req !== latest) return
    days.value = d
    error.value = ''
  } catch (e) {
    if (req === latest) error.value = e instanceof Error ? e.message : 'Échec du chargement.'
  }
}
watch([span, () => props.today, () => props.revision], load, { immediate: true })

// Weight (#124): weigh-ins of the period with their trend, and the expenditure they reveal.
const from = computed(() => addDays(props.today, -(span.value - 1)))
const weights = ref<WeightPoint[]>([])
const exp = ref<Expenditure | null>(null)
const weighing = ref(false)
const toast = useToast()
let latestW = 0
async function loadWeights() {
  const req = ++latestW
  try {
    const [w, e] = await Promise.all([api.weights(from.value, props.today), api.expenditure()])
    if (req !== latestW) return
    weights.value = w
    exp.value = e
  } catch {
    // The rest of the history stays usable; the weight card just stays empty.
  }
}
watch([span, () => props.today, () => props.revision], loadWeights, { immediate: true })
function weighed() {
  weighing.value = false
  loadWeights()
}
const signed = (v: number) => (v > 0 ? '+' : '') + fmt(v)
// Apply the proposed personal adjustment (with the trend weight): only on the user's click.
const applying = ref(false)
async function applyProposal() {
  const p = exp.value?.proposal
  if (!p) return
  applying.value = true
  try {
    const { answers } = await api.profile()
    if (!answers) throw new Error('Remplis d\'abord le questionnaire.')
    const e = p.estimate
    await api.applyProfile({
      answers: { ...answers, adjust_pct: p.adjust_pct, weight_kg: exp.value?.trend_kg ?? answers.weight_kg },
      kcal: e.kcal,
      protein: e.protein,
      carbs: e.carbs,
      fat: e.fat,
    })
    toast.add({ title: `Objectif ajusté : ${fmt(e.kcal)} kcal`, icon: 'i-iconoir-check-circle', color: 'success' })
    await Promise.all([load(), loadWeights()])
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
        <WeightChart v-if="weights.length" :points="weights" :from="from" :to="today" />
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
            :actions="[{ label: 'Appliquer', loading: applying, onClick: applyProposal }]"
          />
          <p v-else-if="exp.expected !== null" class="mt-2 text-sm text-muted">L'estimation colle à ce que tu dépenses vraiment : rien à ajuster.</p>
          <p v-else class="mt-2 text-sm text-muted">Remplis le questionnaire pour comparer avec l'estimation.</p>
        </template>
        <p v-else class="mt-1 text-sm text-muted">{{ exp.missing }}</p>
        <UAlert
          v-if="exp.recalc_suggested"
          class="mt-3"
          color="neutral"
          variant="soft"
          icon="i-iconoir-refresh"
          :title="`Ton poids a changé de ${fmt1(Math.abs((exp.trend_kg ?? 0) - (exp.profile_weight_kg ?? 0)))} kg depuis le questionnaire.`"
          :actions="[{ label: 'Le refaire', to: '/objectifs/questionnaire' }]"
        />
      </UCard>
    </div>

    <WeightSheet v-if="weighing" :day="today" :kg="exp?.trend_kg" @close="weighing = false" @saved="weighed" />
  </section>
</template>
