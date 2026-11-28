<script setup lang="ts">
import { computed } from 'vue'
import type { DaySummary } from '../api'
import { fmt, r0 } from '../format'

const props = defineProps<{ s: DaySummary }>()
const over = computed(() => props.s.remaining_kcal < 0)
const pct = computed(() => Math.min(100, props.s.goals.kcal ? (props.s.totals.kcal / props.s.goals.kcal) * 100 : 0))
const macros = computed(() =>
  ([['Protéines', 'protein', '--prot'], ['Glucides', 'carbs', '--carb'], ['Lipides', 'fat', '--fat']] as const).map(([label, k, color]) => {
    const v = props.s.totals[k], goal = props.s.goals[k]
    const p = goal ? (v / goal) * 100 : 0
    return { label, color, v, goal, width: Math.min(100, p), over: p > 105 }
  }),
)
</script>

<template>
  <section class="card" aria-label="Bilan du jour">
    <div class="kcal">
      <div class="big num">
        {{ over ? '+' + fmt(-s.remaining_kcal) : fmt(s.remaining_kcal) }}<span>{{ over ? 'kcal au-dessus' : 'kcal restantes' }}</span>
      </div>
      <div class="side num">
        <b :class="{ over }">{{ fmt(s.totals.kcal) }}</b> / {{ fmt(s.base_goals.kcal) }} kcal
        <span v-if="s.bonus.kcal > 0" class="bonus">+{{ r0(s.bonus.kcal) }} activité</span>
      </div>
    </div>
    <div class="track"><i :class="{ over }" :style="{ width: pct + '%' }" /></div>
    <div class="macros">
      <div v-for="m in macros" :key="m.label" class="macro" :style="{ '--c': `var(${m.color})` }">
        <div class="lbl">{{ m.label }}</div>
        <div class="val num">{{ r0(m.v) }}<span> / {{ r0(m.goal) }} g</span></div>
        <div class="track"><i :class="{ over: m.over }" :style="{ width: m.width + '%' }" /></div>
      </div>
    </div>
    <div v-if="s.split_pct" class="split num">
      Répartition : {{ s.split_pct.protein }} % protéines · {{ s.split_pct.carbs }} % glucides · {{ s.split_pct.fat }} % lipides
    </div>
  </section>
</template>
