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
import { api, type DayTotal } from '../api'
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
  </section>
</template>
