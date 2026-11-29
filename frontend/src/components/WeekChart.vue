<script setup lang="ts">
import { computed } from 'vue'
import type { DayTotal } from '../api'
import { fmt, parse, r0 } from '../format'

const props = defineProps<{ days: DayTotal[]; selected: string }>()
const W = 340, H = 130, top = 8, base = 104, bw = 30
const gap = (W - bw * 7) / 7

const chart = computed(() => {
  const max = Math.max(...props.days.map((d) => Math.max(d.kcal, d.goal_kcal * 1.15)), 1)
  const y = (v: number) => base - (v / max) * (base - top)
  return props.days.map((d, i) => ({
    x: gap / 2 + i * (bw + gap),
    y: y(d.kcal),
    h: base - y(d.kcal),
    goalY: y(d.goal_kcal),
    kcal: d.kcal,
    over: d.goal_kcal > 0 && d.kcal > d.goal_kcal * 1.05,
    sel: d.day === props.selected,
    label: parse(d.day).toLocaleDateString('fr-FR', { weekday: 'short' }).slice(0, 3),
  }))
})
const avg = computed(() => {
  const logged = props.days.filter((d) => d.kcal > 0)
  return logged.length ? r0(logged.reduce((a, d) => a + d.kcal, 0) / logged.length) : null
})
</script>

<template>
  <UCard class="week">
    <div class="flex items-baseline justify-between">
      <h2 class="font-bold text-highlighted">7 derniers jours</h2>
      <span v-if="avg !== null" class="text-sm text-muted num">moyenne {{ fmt(avg) }} kcal</span>
    </div>
    <svg :viewBox="`0 0 ${W} ${H}`" role="img" aria-label="Calories des 7 derniers jours">
      <line x1="0" :x2="W" :y1="base" :y2="base" stroke="var(--line)" />
      <g v-for="b in chart" :key="b.x">
        <rect v-if="b.kcal > 0" :x="b.x" :y="b.y" :width="bw" :height="b.h" rx="6"
          :fill="b.over ? 'var(--over)' : 'var(--accent)'" :opacity="b.sel ? 1 : 0.55" />
        <line :x1="b.x - 3" :x2="b.x + bw + 3" :y1="b.goalY" :y2="b.goalY" stroke="var(--muted)" stroke-dasharray="3 3" />
        <text :x="b.x + bw / 2" :y="H - 6" text-anchor="middle" font-size="12"
          :fill="b.sel ? 'var(--ink)' : 'var(--muted)'" :font-weight="b.sel ? 700 : 500">{{ b.label }}</text>
      </g>
    </svg>
  </UCard>
</template>
