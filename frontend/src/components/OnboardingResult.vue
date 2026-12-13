<script setup lang="ts">
// Last step of the questionnaire: the proposed goal with the whole computation, the personal
// adjustment (±5 % steps), and the goals to save next to the current ones, editable.
import { computed } from 'vue'
import type { Estimate, Goals } from '../api'
import { fmt, fmt1 } from '../format'
import { workItems } from '../onboarding'

type Editable = { kcal: number | ''; protein: number | ''; carbs: number | ''; fat: number | '' }
const goals = defineModel<Editable>('goals', { required: true })
const props = defineProps<{ estimate: Estimate; current: Goals | null; work: string; adjustPct: number; busy: boolean }>()
const emit = defineEmits<{ adjust: [delta: number] }>()

// Fat is 30 % of kcal unless moved to keep 130 g of carbs or 0.8 g per kg.
const fatNote = computed(() => {
  const e = props.estimate
  const share = Math.round((e.fat * 9 * 100) / e.kcal)
  return Math.abs(share - 30) <= 1
    ? '30 % des kcal en lipides, le reste en glucides'
    : `${share} % des kcal en lipides (ajusté pour garder assez de glucides ou de lipides), le reste en glucides`
})
const workLabel = computed(() => workItems.find((w) => w.value === props.work)?.label ?? '')
const rows = computed(() => {
  const c = props.current
  return [
    { key: 'kcal', label: 'Calories', unit: 'kcal', now: c?.kcal },
    { key: 'protein', label: 'Protéines', unit: 'g', now: c?.protein },
    { key: 'carbs', label: 'Glucides', unit: 'g', now: c?.carbs },
    { key: 'fat', label: 'Lipides', unit: 'g', now: c?.fat },
  ] as const
})
</script>

<template>
  <div class="flex flex-col gap-4">
    <div>
      <p class="text-sm text-muted">Objectif proposé</p>
      <p class="text-3xl font-extrabold text-highlighted num">{{ fmt(estimate.kcal) }} kcal</p>
      <p v-if="!estimate.sport_in_goal" class="text-sm text-muted">+ la moitié de chaque séance de sport notée (400 kcal au plus)</p>
    </div>
    <ol class="calc text-sm num">
      <li>
        <span>Repos</span><b>{{ fmt(estimate.bmr) }} kcal</b>
        <small v-if="estimate.bmr_cunningham !== null">moyenne de deux formules ({{ fmt(estimate.bmr_mifflin) }} et {{ fmt(estimate.bmr_cunningham) }}), {{ fmt1(estimate.body_fat_pct) }} % de masse grasse</small>
        <small v-else>formule Mifflin-St Jeor</small>
      </li>
      <li><span>× activité {{ workLabel.toLowerCase() }}</span><b>× {{ estimate.pal.toLocaleString('fr-FR') }}</b><small>sans le sport</small></li>
      <li v-if="estimate.sport_in_goal"><span>+ sport habituel</span><b>+ {{ fmt(estimate.sport_kcal) }} kcal</b><small>la moitié de sa dépense, chaque jour</small></li>
      <li>
        <span>Ajustement personnel</span>
        <span class="flex items-center gap-1">
          <UButton size="xs" color="neutral" variant="soft" icon="i-iconoir-minus" :disabled="adjustPct <= -20 || busy" aria-label="Je dépense moins" @click="emit('adjust', -5)" />
          <b class="min-w-12 text-center">{{ adjustPct > 0 ? '+' : '' }}{{ adjustPct }} %</b>
          <UButton size="xs" color="neutral" variant="soft" icon="i-iconoir-plus" :disabled="adjustPct >= 20 || busy" aria-label="Je dépense plus" @click="emit('adjust', 5)" />
        </span>
        <small>si tu sais que tu dépenses moins (ou plus) que l'estimation</small>
      </li>
      <li><span>= dépense estimée</span><b>{{ fmt(estimate.maintenance) }} kcal</b></li>
      <li v-if="estimate.aim !== 'maintain'">
        <span>{{ estimate.aim === 'lose' ? 'Déficit' : 'Surplus' }}</span><b>{{ estimate.kcal > estimate.maintenance ? '+' : '' }}{{ fmt(estimate.kcal - estimate.maintenance) }} kcal</b>
        <small>≈ {{ fmt1(Math.abs(estimate.pace_kg_week)) }} kg / semaine</small>
      </li>
      <li><span>Protéines</span><b>{{ fmt(estimate.protein) }} g</b><small>sur un poids de référence de {{ fmt1(estimate.reference_weight_kg) }} kg</small></li>
      <li><span>Lipides, glucides</span><b>{{ fmt(estimate.fat) }} g, {{ fmt(estimate.carbs) }} g</b><small>{{ fatNote }}</small></li>
    </ol>
    <UAlert v-for="w in estimate.warnings" :key="w" color="warning" variant="soft" icon="i-iconoir-warning-triangle" :title="w" />

    <div>
      <p class="mb-2 font-semibold text-highlighted">Tes objectifs</p>
      <div class="goalcmp text-sm">
        <span />
        <span class="text-muted">Actuel</span>
        <span class="text-muted">Nouveau</span>
        <template v-for="r in rows" :key="r.key">
          <span>{{ r.label }}</span>
          <span class="num text-muted">{{ r.now !== undefined ? `${fmt(r.now)} ${r.unit}` : '–' }}</span>
          <UInput v-model="goals[r.key]" type="number" inputmode="numeric" :aria-label="`${r.label}, nouvel objectif`" size="sm" class="w-full"><template #trailing><span class="text-xs text-muted">{{ r.unit }}</span></template></UInput>
        </template>
      </div>
    </div>
    <p class="text-xs text-muted">Estimation indicative (±10 % environ), pas un avis médical.</p>
  </div>
</template>
