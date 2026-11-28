<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { api, type DaySummary, type DayTotal } from './api'
import EditSheet, { type Editing } from './components/EditSheet.vue'
import SummaryCard from './components/SummaryCard.vue'
import WeekChart from './components/WeekChart.vue'
import { SLOTS, addDays, parse, r0, r1, today } from './format'

const day = ref(today())
const summary = ref<DaySummary | null>(null)
const week = ref<DayTotal[]>([])
const error = ref('')
const editing = ref<Editing | null>(null)

const title = computed(() => {
  const t = today()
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
  const d = day.value
  try {
    const [s, w] = await Promise.all([api.day(d), api.range(addDays(d, -6), d)])
    if (d !== day.value) return
    summary.value = s
    week.value = w
    error.value = ''
  } catch {
    error.value = "Impossible de joindre l'API."
  }
}

watch(day, load)
onMounted(load)
// The agent logs entries through MCP: refresh when the tab comes back.
const onVisible = () => document.visibilityState === 'visible' && load()
onMounted(() => document.addEventListener('visibilitychange', onVisible))
onBeforeUnmount(() => document.removeEventListener('visibilitychange', onVisible))

function onSaved() {
  editing.value = null
  load()
}
</script>

<template>
  <main>
    <div class="daybar">
      <button class="iconbtn" aria-label="Jour précédent" @click="day = addDays(day, -1)">‹</button>
      <h1>{{ title }}<small>{{ subtitle }}</small></h1>
      <button class="iconbtn" aria-label="Jour suivant" :disabled="day >= today()" @click="day = addDays(day, 1)">›</button>
    </div>

    <p v-if="error" class="notice">{{ error }}</p>

    <div v-if="summary" class="layout">
      <SummaryCard class="area-summary" :s="summary" />

      <div class="area-entries">
      <div class="col">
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
      <div v-if="!summary.activities.length" class="empty desktop-only">Aucune activité ce jour-là.</div>
      <section v-if="summary.activities.length" class="slot">
        <div class="slot-head">
          <h2>Activité</h2>
          <span v-if="summary.bonus.kcal > 0" class="num">bonus +{{ r0(summary.bonus.kcal) }} kcal{{ summary.bonus.kcal >= 400 ? ' (plafond)' : '' }}</span>
        </div>
        <button v-for="a in summary.activities" :key="a.id" type="button" class="meal act" @click="editing = { kind: 'activity', item: a }">
          <span class="name">{{ a.name }}</span>
          <span class="kc num">−{{ r0(a.kcal) }} kcal</span>
          <span class="mac num">{{ a.minutes ? r0(a.minutes) + ' min · ' : '' }}bonus {{ Math.round(a.kcal / 2) }} kcal</span>
          <span v-if="a.note" class="note">{{ a.note }}</span>
        </button>
      </section>
      </div>
      </div>

      <WeekChart class="area-week" :days="week" :selected="day" />
    </div>
    <div v-else-if="!error" class="empty">Chargement…</div>

    <EditSheet v-if="editing" :key="editing.item.id" :editing="editing" @close="editing = null" @saved="onSaved" />
  </main>
</template>
