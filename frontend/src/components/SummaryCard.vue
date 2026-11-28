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
  <UCard aria-label="Bilan du jour">
    <div class="flex flex-wrap items-baseline justify-between gap-3">
      <div class="num">
        <span class="text-5xl font-extrabold text-highlighted tracking-tight">{{ over ? '+' + fmt(-s.remaining_kcal) : fmt(s.remaining_kcal) }}</span>
        <span class="ml-1 text-muted">{{ over ? 'kcal au-dessus' : 'kcal restantes' }}</span>
      </div>
      <div class="text-sm text-muted num text-right">
        <b :class="over ? 'text-error' : 'text-highlighted'">{{ fmt(s.totals.kcal) }}</b> / {{ fmt(s.base_goals.kcal) }} kcal
        <UBadge v-if="s.bonus.kcal > 0" variant="soft" size="sm" class="ml-1">+{{ r0(s.bonus.kcal) }} activité</UBadge>
      </div>
    </div>
    <UProgress class="mt-3" :model-value="pct" :color="over ? 'error' : 'primary'" aria-label="Calories consommées" />
    <div class="mt-5 grid grid-cols-3 gap-3">
      <div v-for="m in macros" :key="m.label">
        <div class="text-sm text-muted"><span class="macro-dot" :style="{ background: `var(${m.color})` }" />{{ m.label }}</div>
        <div class="num"><b class="text-lg text-highlighted">{{ r0(m.v) }}</b><span class="text-sm text-muted"> / {{ r0(m.goal) }} g</span></div>
        <div class="bar mt-1"><i :style="{ width: m.width + '%', background: m.over ? 'var(--over)' : `var(${m.color})` }" /></div>
      </div>
    </div>
    <p v-if="s.split_pct" class="mt-4 text-sm text-muted num">
      Répartition : {{ s.split_pct.protein }} % protéines · {{ s.split_pct.carbs }} % glucides · {{ s.split_pct.fat }} % lipides
    </p>
  </UCard>
</template>
