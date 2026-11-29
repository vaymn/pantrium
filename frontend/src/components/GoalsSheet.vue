<script setup lang="ts">
import Sheet from './Sheet.vue'
import { computed, onMounted, reactive, ref } from 'vue'
import { api } from '../api'
import { fmt, r0 } from '../format'
import { isBlank, num, valid } from '../numbers'

const emit = defineEmits<{ close: []; saved: []; questionnaire: [] }>()
const f = reactive({ kcal: '' as number | '', protein: '' as number | '', carbs: '' as number | '', fat: '' as number | '', weight_kg: '' as number | '' })
const error = ref('')
const busy = ref(false)

onMounted(async () => {
  try {
    const g = await api.goals()
    Object.assign(f, { kcal: g.kcal, protein: g.protein, carbs: g.carbs, fat: g.fat, weight_kg: g.weight_kg ?? '' })
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec.'
  }
})

const fromMacros = computed(() => {
  const k = num(f.protein) * 4 + num(f.carbs) * 4 + num(f.fat) * 9
  return Number.isFinite(k) ? r0(k) : null
})

async function save() {
  const [kcal, protein, carbs, fat] = [f.kcal, f.protein, f.carbs, f.fat].map(num)
  const weight_kg = isBlank(f.weight_kg) ? null : num(f.weight_kg)
  if (![kcal, protein, carbs, fat].every(valid) || (weight_kg !== null && !valid(weight_kg))) {
    error.value = 'Les objectifs doivent être des nombres positifs.'
    return
  }
  busy.value = true
  error.value = ''
  try {
    await api.updateGoals({ kcal, protein, carbs, fat, weight_kg })
    emit('saved')
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec, réessaie.'
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <Sheet title="Objectifs journaliers" description="Les jours d'activité, la moitié de la dépense s'ajoute à l'objectif (400 kcal au plus), surtout en glucides." @close="emit('close')" @submit="save">
      <div class="grid grid-cols-2 gap-3 sm:grid-cols-4">
        <UFormField label="kcal"><UInput v-model="f.kcal" type="number" inputmode="numeric" min="0" class="w-full" /></UFormField>
        <UFormField label="Protéines g"><UInput v-model="f.protein" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
        <UFormField label="Glucides g"><UInput v-model="f.carbs" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
        <UFormField label="Lipides g"><UInput v-model="f.fat" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
      </div>
    <p v-if="fromMacros !== null" class="text-sm text-muted num">
      Les macros font {{ fmt(fromMacros) }} kcal.
      <UButton v-if="fromMacros !== num(f.kcal)" variant="link" size="sm" class="p-0" @click="f.kcal = fromMacros">Utiliser cette valeur</UButton>
    </p>
    <UFormField label="Poids (kg), pour estimer les activités"><UInput v-model="f.weight_kg" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    <template #actions="{ form }">
      <UButton variant="ghost" icon="i-iconoir-list" @click="emit('questionnaire')">Refaire le questionnaire</UButton>
      <UButton type="submit" :form="form" :loading="busy">Enregistrer</UButton>
    </template>
  </Sheet>
</template>
