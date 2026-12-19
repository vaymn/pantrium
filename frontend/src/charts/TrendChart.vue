<script setup lang="ts">
// Readings over a period: each reading a light dot and a line, either the readings' trend
// (weigh-ins: the 7-day mean, what matters as the day's weight varies ±1 kg with water) or, without
// one, the readings themselves joined (body measurements). Same conventions as BarChart: drawn at
// its real pixel width, hover / focus a reading for exact values.
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { addDays, fmt1, parse } from '../format'

interface TrendPoint { day: string; value: number; trend?: number; note?: string | null }
const props = defineProps<{
  points: TrendPoint[]
  from: string
  to: string
  title: string
  /** Unit after each value, e.g. "kg". */
  unit: string
  /** Legend of the dots, e.g. "pesée". */
  dot: string
  /** Legend of the trend line; without one, no legend and the line joins the readings. */
  trendLabel?: string
  /** No caption (the title is shown above by the parent); the title still names the chart. */
  bare?: boolean
}>()
const trendOf = (p: TrendPoint) => p.trend ?? p.value

const plot = ref<HTMLElement | null>(null)
const width = ref(640)
let ro: ResizeObserver | undefined
onMounted(() => {
  ro = new ResizeObserver(([e]) => (width.value = Math.max(200, Math.round(e.contentRect.width))))
  if (plot.value) ro.observe(plot.value)
})
onBeforeUnmount(() => ro?.disconnect())

const left = 40, right = 10, top = 10, bottom = 24
const W = computed(() => width.value)
const H = computed(() => Math.round(Math.min(220, Math.max(140, width.value * 0.32))))
const plotW = computed(() => W.value - left - right)
const plotH = computed(() => H.value - top - bottom)

const days = computed(() => {
  const out: string[] = []
  for (let d = props.from; d <= props.to; d = addDays(d, 1)) out.push(d)
  return out
})
const x = (day: string) => {
  const i = days.value.indexOf(day)
  return left + ((i + 0.5) / Math.max(1, days.value.length)) * plotW.value
}
// Whole units around the data, at least 2 tall.
const range = computed(() => {
  const vs = props.points.flatMap((p) => [p.value, trendOf(p)])
  let lo = Math.floor(Math.min(...vs)), hi = Math.ceil(Math.max(...vs))
  if (hi - lo < 2) { lo -= 1; hi += 1 }
  return { lo, hi }
})
const y = (v: number) => top + plotH.value - ((v - range.value.lo) / (range.value.hi - range.value.lo)) * plotH.value
const ticks = computed(() => {
  const { lo, hi } = range.value
  return [lo, (lo + hi) / 2, hi]
})
const line = computed(() => props.points.map((p, i) => `${i ? 'L' : 'M'}${x(p.day).toFixed(1)},${y(trendOf(p)).toFixed(1)}`).join(' '))
const every = computed(() => Math.max(1, Math.ceil(44 / (plotW.value / Math.max(1, days.value.length)))))
const label = (d: string) => parse(d).toLocaleDateString('fr-FR', { day: 'numeric', month: 'numeric' })
const long = (d: string) => parse(d).toLocaleDateString('fr-FR', { weekday: 'long', day: 'numeric', month: 'long' })

const hover = ref<number | null>(null)
const tip = computed(() => {
  if (hover.value === null) return null
  const p = props.points[hover.value]!
  const px = x(p.day)
  return { p, leftPct: (px / W.value) * 100, alignRight: px > W.value * 0.7 }
})
</script>

<template>
  <figure class="chart wchart">
    <figcaption v-if="!bare" class="mb-2 flex flex-wrap items-baseline justify-between gap-2">
      <span class="font-bold text-highlighted">{{ title }}</span>
      <span v-if="trendLabel" class="flex gap-3 text-xs text-muted">
        <span class="flex items-center gap-1"><i class="wdot" aria-hidden="true" />{{ dot }}</span>
        <span class="flex items-center gap-1"><i class="wline" aria-hidden="true" />{{ trendLabel }}</span>
      </span>
    </figcaption>
    <div ref="plot" class="chart-plot">
      <svg :viewBox="`0 0 ${W} ${H}`" role="img" :aria-label="`${title}, ${points.length} × ${dot}`" @mouseleave="hover = null">
        <g class="grid">
          <g v-for="t in ticks" :key="t">
            <line :x1="left" :x2="W - right" :y1="y(t)" :y2="y(t)" />
            <text :x="left - 6" :y="y(t) + 4" text-anchor="end">{{ fmt1(t) }}</text>
          </g>
        </g>
        <template v-for="(d, i) in days" :key="d">
          <text v-if="(days.length - 1 - i) % every === 0" class="xlabel" :x="x(d)" :y="H - 6" text-anchor="middle">{{ label(d) }}</text>
        </template>
        <path :d="line" class="wtrend" fill="none" />
        <g v-for="(p, i) in points" :key="p.day">
          <circle :cx="x(p.day)" :cy="y(p.value)" :r="hover === i ? 5 : 3.5" class="wpoint" />
          <rect
            class="hit"
            :x="x(p.day) - 12"
            :y="top"
            width="24"
            :height="plotH"
            tabindex="0"
            :aria-label="`${long(p.day)} : ${fmt1(p.value)} ${unit}${p.trend !== undefined ? `, tendance ${fmt1(p.trend)} ${unit}` : ''}`"
            @mouseenter="hover = i"
            @click="hover = hover === i ? null : i"
            @focus="hover = i"
            @blur="hover = null"
          />
        </g>
      </svg>
      <div v-if="tip" class="tooltip" :class="{ right: tip.alignRight }" :style="{ left: tip.leftPct + '%' }" aria-hidden="true">
        <b>{{ long(tip.p.day) }}</b>
        <span class="num">{{ fmt1(tip.p.value) }} {{ unit }}</span>
        <span v-if="tip.p.trend !== undefined" class="num muted">tendance {{ fmt1(tip.p.trend) }} {{ unit }}</span>
        <span v-if="tip.p.note" class="muted">{{ tip.p.note }}</span>
      </div>
    </div>
  </figure>
</template>
