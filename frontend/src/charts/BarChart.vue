<script setup lang="ts">
// One series of daily bars with that day's goal as a dashed tick. Single series: no legend,
// the title names it. Hover/focus a day to read exact values.
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { parse } from '../format'

export interface Bar { day: string; value: number; goal: number }

const props = defineProps<{ title: string; unit: string; color: string; bars: Bar[] }>()

// The SVG is drawn at its real pixel width (viewBox = rendered size), so text stays 12px
// instead of scaling with the chart.
const plot = ref<HTMLElement | null>(null)
const width = ref(640)
let ro: ResizeObserver | undefined
onMounted(() => {
  ro = new ResizeObserver(([e]) => (width.value = Math.max(200, Math.round(e.contentRect.width))))
  if (plot.value) ro.observe(plot.value)
})
onBeforeUnmount(() => ro?.disconnect())

const left = 40, right = 8, top = 10, bottom = 24
const W = computed(() => width.value)
const H = computed(() => Math.round(Math.min(220, Math.max(140, width.value * 0.32))))
const plotW = computed(() => W.value - left - right)
const plotH = computed(() => H.value - top - bottom)
const hover = ref<number | null>(null)

const max = computed(() => {
  const m = Math.max(...props.bars.map((b) => Math.max(b.value, b.goal)), 0) * 1.08
  // A "nice" mid tick (1–10 × 10^n, raw >= 5 so it stays an integer): max and max/2 are both round.
  const raw = Math.max(m, 10) / 2
  const pow = 10 ** Math.floor(Math.log10(raw))
  const step = [1, 1.5, 2, 2.5, 3, 4, 5, 6, 8, 10].map((k) => k * pow).find((s) => s >= raw) ?? 10 * pow
  return step * 2
})
const y = (v: number) => top + plotH.value - (v / max.value) * plotH.value
const slot = computed(() => plotW.value / Math.max(1, props.bars.length))
const bw = computed(() => Math.max(3, Math.min(28, slot.value - 2)))
const ticks = computed(() => [0, max.value / 2, max.value])

// Bar with 4px rounded top, flat on the baseline.
function barPath(i: number, v: number) {
  const x = left + i * slot.value + (slot.value - bw.value) / 2
  const y0 = top + plotH.value
  const y1 = y(v)
  const r = Math.min(4, bw.value / 2, y0 - y1)
  return `M${x},${y0} V${y1 + r} Q${x},${y1} ${x + r},${y1} H${x + bw.value - r} Q${x + bw.value},${y1} ${x + bw.value},${y1 + r} V${y0} Z`
}

// Enough room between x labels: short weekday names (~30px) for a week, dates (~44px) otherwise.
const bars7 = computed(() => props.bars.length <= 7)
const every = computed(() => Math.max(1, Math.ceil((bars7.value ? 30 : 44) / slot.value)))
const label = (d: string) =>
  props.bars.length <= 7
    ? parse(d).toLocaleDateString('fr-FR', { weekday: 'short' }).slice(0, 3)
    : parse(d).toLocaleDateString('fr-FR', { day: 'numeric', month: 'numeric' })
const long = (d: string) => parse(d).toLocaleDateString('fr-FR', { weekday: 'long', day: 'numeric', month: 'long' })
const fmt = (v: number) => Math.round(v).toLocaleString('fr-FR')

const tip = computed(() => {
  if (hover.value === null) return null
  const b = props.bars[hover.value]
  const x = left + (hover.value + 0.5) * slot.value
  return { b, leftPct: (x / W.value) * 100, alignRight: x > W.value * 0.7 }
})
</script>

<template>
  <figure class="chart">
    <figcaption class="mb-2 font-bold text-highlighted">{{ title }}</figcaption>
    <div ref="plot" class="chart-plot">
      <svg :viewBox="`0 0 ${W} ${H}`" role="img" :aria-label="`${title}, ${bars.length} jours`" @mouseleave="hover = null">
        <g class="grid">
          <g v-for="t in ticks" :key="t">
            <line :x1="left" :x2="W - right" :y1="y(t)" :y2="y(t)" />
            <text :x="left - 6" :y="y(t) + 4" text-anchor="end">{{ fmt(t) }}</text>
          </g>
        </g>
        <g v-for="(b, i) in bars" :key="b.day">
          <path v-if="b.value > 0" :d="barPath(i, b.value)" :fill="color" :opacity="hover === null || hover === i ? 1 : 0.45" />
          <line
            v-if="b.goal > 0"
            class="goal"
            :x1="left + i * slot + (slot - bw) / 2 - 2"
            :x2="left + i * slot + (slot + bw) / 2 + 2"
            :y1="y(b.goal)"
            :y2="y(b.goal)"
          />
          <text v-if="(bars.length - 1 - i) % every === 0" class="xlabel" :x="left + (i + 0.5) * slot" :y="H - 6" text-anchor="middle">{{ label(b.day) }}</text>
          <!-- Hit target: the full column, larger than the bar. -->
          <rect
            class="hit"
            :x="left + i * slot"
            :y="top"
            :width="slot"
            :height="plotH"
            tabindex="0"
            :aria-label="`${long(b.day)} : ${fmt(b.value)} ${unit}, objectif ${fmt(b.goal)}`"
            @mouseenter="hover = i"
            @click="hover = hover === i ? null : i"
            @focus="hover = i"
            @blur="hover = null"
          />
        </g>
      </svg>
      <div v-if="tip" class="tooltip" :class="{ right: tip.alignRight }" :style="{ left: tip.leftPct + '%' }" aria-hidden="true">
        <b>{{ long(tip.b.day) }}</b>
        <span class="num"><i class="swatch" :style="{ background: color }" />{{ fmt(tip.b.value) }} {{ unit }}</span>
        <span class="num muted">objectif {{ fmt(tip.b.goal) }} {{ unit }}</span>
      </div>
    </div>
  </figure>
</template>
