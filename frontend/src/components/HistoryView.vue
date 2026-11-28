<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { api, type DayTotal } from '../api'
import { addDays, parse, r0, r1 } from '../format'
import BarChart from './BarChart.vue'

const g = (v: number) => r1(v).toLocaleString('fr-FR')

// `revision` changes whenever data was saved elsewhere (goals, meals...): reload then.
const props = defineProps<{ today: string; revision: number }>()

const span = ref<7 | 30>(7)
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
const short = (d: string) => parse(d).toLocaleDateString('fr-FR', { weekday: 'short', day: 'numeric', month: 'short' })
</script>

<template>
  <section class="history">
    <div class="history-head">
      <div class="segmented" role="group" aria-label="Période">
        <button type="button" :aria-pressed="span === 7" @click="span = 7">7 jours</button>
        <button type="button" :aria-pressed="span === 30" @click="span = 30">30 jours</button>
      </div>
      <button type="button" class="linkbtn" @click="showTable = !showTable">{{ showTable ? 'Graphiques' : 'Tableau' }}</button>
    </div>
    <p v-if="error" class="notice">{{ error }}</p>

    <div class="tiles">
      <div class="tile"><span>Moyenne</span><b class="num">{{ r0(stats.kcal).toLocaleString('fr-FR') }}</b><small>kcal / jour noté</small></div>
      <div class="tile">
        <span>Écart à l'objectif</span><b class="num">{{ stats.gap > 0 ? '+' : '' }}{{ r0(stats.gap).toLocaleString('fr-FR') }}</b><small>kcal / jour noté</small>
      </div>
      <div class="tile"><span>Jours notés</span><b class="num">{{ logged.length }} / {{ days.length }}</b><small>&nbsp;</small></div>
      <div class="tile"><span>Activité</span><b class="num">{{ r0(stats.burned) }}</b><small>kcal dépensées / jour</small></div>
      <div class="tile"><span>Protéines</span><b class="num">{{ g(stats.protein) }} g</b><small>/ jour noté</small></div>
      <div class="tile"><span>Glucides</span><b class="num">{{ g(stats.carbs) }} g</b><small>/ jour noté</small></div>
      <div class="tile"><span>Lipides</span><b class="num">{{ g(stats.fat) }} g</b><small>/ jour noté</small></div>
    </div>

    <template v-if="!showTable">
      <div class="card"><BarChart title="Calories" unit="kcal" color="var(--accent)" :bars="series((d) => d.kcal, (d) => d.goal_kcal)" /></div>
      <div class="charts3">
        <div class="card"><BarChart title="Protéines" unit="g" color="var(--prot)" :bars="series((d) => d.protein, (d) => d.goal_protein)" /></div>
        <div class="card"><BarChart title="Glucides" unit="g" color="var(--carb)" :bars="series((d) => d.carbs, (d) => d.goal_carbs)" /></div>
        <div class="card"><BarChart title="Lipides" unit="g" color="var(--fat)" :bars="series((d) => d.fat, (d) => d.goal_fat)" /></div>
      </div>
      <p class="hint">Trait pointillé : objectif du jour, ajusté par le bonus d'activité. Survole un jour pour le détail.</p>
    </template>

    <div v-else class="card table-wrap">
      <table class="num">
        <thead>
          <tr><th>Jour</th><th>kcal</th><th>Objectif</th><th>Prot. g</th><th>Gluc. g</th><th>Lip. g</th><th>Activité</th></tr>
        </thead>
        <tbody>
          <tr v-for="d in [...days].reverse()" :key="d.day">
            <td>{{ short(d.day) }}</td>
            <td>{{ r0(d.kcal) }}</td>
            <td>{{ r0(d.goal_kcal) }}</td>
            <td>{{ r1(d.protein) }}</td>
            <td>{{ r1(d.carbs) }}</td>
            <td>{{ r1(d.fat) }}</td>
            <td>{{ r0(d.burned) }}</td>
          </tr>
        </tbody>
      </table>
    </div>
  </section>
</template>
