<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { api, type DayTotal } from '../api'
import { addDays, parse, r0, r1 } from '../format'
import BarChart from './BarChart.vue'
import type { TableColumn, TabsItem } from '@nuxt/ui'

const g = (v: number) => r1(v).toLocaleString('fr-FR')

// `revision` changes whenever data was saved elsewhere (goals, meals...): reload then.
const props = defineProps<{ today: string; revision: number }>()

const span = ref<7 | 30>(7)
const fontsKey = ref('fallback')
document.fonts?.ready.then(() => (fontsKey.value = 'fonts'))
const spans: TabsItem[] = [{ label: '7 jours', value: '7' }, { label: '30 jours', value: '30' }]
const spanTab = computed({ get: () => String(span.value), set: (v) => (span.value = v === '30' ? 30 : 7) })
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
  burned: avg((d) => d.burned, days.value),
}))

const series = (v: (d: DayTotal) => number, g: (d: DayTotal) => number) => days.value.map((d) => ({ day: d.day, value: v(d), goal: g(d) }))
const tiles = computed(() => [
  { label: 'Moyenne', value: r0(stats.value.kcal).toLocaleString('fr-FR'), unit: 'kcal / jour noté' },
  { label: "Écart à l'objectif", value: (stats.value.gap > 0 ? '+' : '') + r0(stats.value.gap).toLocaleString('fr-FR'), unit: 'kcal / jour noté' },
  { label: 'Jours notés', value: `${logged.value.length} / ${days.value.length}`, unit: '' },
  { label: 'Activité', value: String(r0(stats.value.burned)), unit: 'kcal dépensées / jour' },
  { label: 'Protéines', value: `${g(stats.value.protein)} g`, unit: '/ jour noté' },
  { label: 'Glucides', value: `${g(stats.value.carbs)} g`, unit: '/ jour noté' },
  { label: 'Lipides', value: `${g(stats.value.fat)} g`, unit: '/ jour noté' },
])
const rows = computed(() => [...days.value].reverse())
const columns: TableColumn<DayTotal>[] = [
  { accessorKey: 'day', header: 'Jour', cell: ({ row }) => short(row.original.day) },
  { accessorKey: 'kcal', header: 'kcal', cell: ({ row }) => r0(row.original.kcal) },
  { accessorKey: 'goal_kcal', header: 'Objectif', cell: ({ row }) => r0(row.original.goal_kcal) },
  { accessorKey: 'protein', header: 'Prot. g', cell: ({ row }) => g(row.original.protein) },
  { accessorKey: 'carbs', header: 'Gluc. g', cell: ({ row }) => g(row.original.carbs) },
  { accessorKey: 'fat', header: 'Lip. g', cell: ({ row }) => g(row.original.fat) },
  { accessorKey: 'burned', header: 'Activité', cell: ({ row }) => r0(row.original.burned) },
]
const short = (d: string) => parse(d).toLocaleDateString('fr-FR', { weekday: 'short', day: 'numeric', month: 'short' })
</script>

<template>
  <section class="flex flex-col gap-4">
    <div class="flex items-center justify-between gap-3">
      <UTabs :key="fontsKey" v-model="spanTab" :items="spans" :content="false" variant="pill" size="md" aria-label="Période" :ui="{ trigger: 'grow-0 px-4' }" />
      <UButton variant="ghost" :icon="showTable ? 'i-iconoir-stats-report' : 'i-iconoir-table'" @click="showTable = !showTable">{{ showTable ? 'Graphiques' : 'Tableau' }}</UButton>
    </div>
    <UAlert v-if="error" color="error" variant="soft" :title="error" />

    <div class="tiles">
      <UCard v-for="t in tiles" :key="t.label" :ui="{ body: 'p-3 sm:p-4' }">
        <div class="text-sm text-muted">{{ t.label }}</div>
        <div class="text-2xl font-extrabold text-highlighted num">{{ t.value }}</div>
        <div class="text-xs text-muted">{{ t.unit }}</div>
      </UCard>
    </div>

    <template v-if="!showTable">
      <UCard><BarChart title="Calories" unit="kcal" color="var(--accent)" :bars="series((d) => d.kcal, (d) => d.goal_kcal)" /></UCard>
      <div class="charts3">
        <UCard><BarChart title="Protéines" unit="g" color="var(--prot)" :bars="series((d) => d.protein, (d) => d.goal_protein)" /></UCard>
        <UCard><BarChart title="Glucides" unit="g" color="var(--carb)" :bars="series((d) => d.carbs, (d) => d.goal_carbs)" /></UCard>
        <UCard><BarChart title="Lipides" unit="g" color="var(--fat)" :bars="series((d) => d.fat, (d) => d.goal_fat)" /></UCard>
      </div>
      <p class="text-sm text-muted">Trait pointillé : objectif du jour, ajusté par le bonus d'activité. Survole ou touche un jour pour le détail.</p>
    </template>

    <UCard v-else :ui="{ body: 'p-0 sm:p-0' }">
      <UTable :data="rows" :columns="columns" class="num" />
    </UCard>
  </section>
</template>
