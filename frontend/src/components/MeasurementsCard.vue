<script setup lang="ts">
// Body measurements in the History (#186): one measurement at a time over the period (the waist
// by default), its change, the entries to edit or delete, and a button to log new ones.
import { computed, ref, watch } from 'vue'
import { api, type Measurement } from '../api'
import TrendChart from '../charts/TrendChart.vue'
import { useLatestLoad } from '../composables/load'
import { changed } from '../composables/revision'
import { useSheet } from '../composables/sheets'
import { now } from '../composables/today'
import { fmt1, parse } from '../format'
import { measures, present, signedChange, type MeasureKey } from '../measurements'
import MeasurementsSheet from '../sheets/MeasurementsSheet.vue'

const props = defineProps<{ from: string; to: string }>()

const entries = ref<Measurement[]>([])
const { error } = useLatestLoad(() => api.measurements(props.from, props.to), (l) => (entries.value = l), [() => props.from, () => props.to])

// The measurements with at least one value in the period; the waist first when there is one.
const available = computed(() => measures.filter((m) => entries.value.some((e) => e[m.key] !== null)))
const picked = ref<MeasureKey>('waist')
watch(available, (a) => {
  if (a.length && !a.some((m) => m.key === picked.value)) picked.value = a[0]!.key
})
const items = computed(() => available.value.map((m) => ({ label: m.label, value: m.key })))
const measure = computed(() => measures.find((m) => m.key === picked.value)!)
const label = computed(() => measure.value.label)

const points = computed(() =>
  entries.value.flatMap((e) => (e[picked.value] !== null ? [{ day: e.day, value: e[picked.value]!, note: e.note }] : [])),
)
const short = (d: string) => parse(d).toLocaleDateString('fr-FR', { day: 'numeric', month: 'long' })
const change = computed(() => {
  const p = points.value
  if (p.length < 2) return null
  return { text: signedChange(p[p.length - 1]!.value - p[0]!.value, measure.value), since: short(p[0]!.day) }
})

const newest = computed(() => [...entries.value].reverse())
const summary = (e: Measurement) =>
  present(e)
    .map((m) => `${m.label} ${fmt1(e[m.key]!)}${m.unit === '%' ? ' %' : ''}`)
    .join(' · ')

// The sheet: a new entry (today), or an entry of the list to edit.
const editing = useSheet<Measurement | 'new' | null>(null)
function saved() {
  editing.value = null
  changed()
}
</script>

<template>
  <UCard data-testid="measurements">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <h2 class="font-bold text-highlighted">Mensurations</h2>
      <USelect v-if="items.length > 1" v-model="picked" :items="items" aria-label="Mesure affichée" class="w-44" />
    </div>
    <UAlert v-if="error" class="mt-2" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    <p v-else-if="!entries.length" class="mt-1 text-sm text-muted">Aucun relevé sur la période. Le tour de taille peut baisser quand la balance stagne : mesure-le de temps en temps.</p>
    <template v-else>
      <p class="mt-1 text-sm num" data-testid="measure-change">
        <template v-if="change"><b class="text-highlighted">{{ label }} : {{ change.text }}</b> <span class="text-muted">depuis le {{ change.since }}</span></template>
        <span v-else class="text-muted">{{ label }} : {{ fmt1(points[0]!.value) }} {{ measure.unit }} le {{ short(points[0]!.day) }}. Un autre relevé montrera l'évolution.</span>
      </p>
      <TrendChart v-if="points.length > 1" class="mt-3" :points="points" :from="from" :to="to" :title="label" :unit="measure.unit" dot="relevé" bare />
      <ul class="mt-3 flex flex-col divide-y divide-default">
        <li v-for="e in newest" :key="e.day">
          <button type="button" class="flex w-full flex-col items-start gap-0.5 py-2 text-start hover:bg-elevated/50" :aria-label="`Modifier le relevé du ${short(e.day)}`" @click="editing = e">
            <span class="text-sm font-semibold text-highlighted">{{ short(e.day) }}</span>
            <span class="text-sm text-muted num">{{ summary(e) }}</span>
            <span v-if="e.note" class="text-xs text-dimmed">{{ e.note }}</span>
          </button>
        </li>
      </ul>
    </template>
    <UButton class="mt-3" variant="soft" icon="i-iconoir-plus" @click="editing = 'new'">Noter mes mensurations</UButton>
  </UCard>
  <MeasurementsSheet
    v-if="editing"
    :day="editing === 'new' ? now : editing.day"
    :entry="editing === 'new' ? null : editing"
    @close="editing = null"
    @saved="saved"
  />
</template>
