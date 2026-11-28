<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import { api } from '../api'
import { r0 } from '../format'
import { isBlank, num, valid } from '../numbers'

const emit = defineEmits<{ close: []; saved: [] }>()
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
  <div class="scrim" @click.self="emit('close')">
    <form class="sheet" novalidate @submit.prevent="save">
      <div class="sheet-head">
        <h2>Objectifs journaliers</h2>
        <button type="button" class="iconbtn" aria-label="Fermer" @click="emit('close')">×</button>
      </div>
      <div class="grid4">
        <div class="field"><label for="gKcal">kcal</label><input id="gKcal" v-model="f.kcal" type="number" inputmode="numeric" min="0" /></div>
        <div class="field"><label for="gP">Protéines g</label><input id="gP" v-model="f.protein" type="number" inputmode="numeric" min="0" /></div>
        <div class="field"><label for="gG">Glucides g</label><input id="gG" v-model="f.carbs" type="number" inputmode="numeric" min="0" /></div>
        <div class="field"><label for="gL">Lipides g</label><input id="gL" v-model="f.fat" type="number" inputmode="numeric" min="0" /></div>
      </div>
      <p v-if="fromMacros !== null" class="hint num">
        Les macros font {{ fromMacros }} kcal.
        <button v-if="fromMacros !== num(f.kcal)" type="button" class="linkbtn" @click="f.kcal = fromMacros">Utiliser cette valeur</button>
      </p>
      <div class="field"><label for="gW">Poids (kg), pour estimer les activités</label><input id="gW" v-model="f.weight_kg" type="number" inputmode="decimal" min="0" step="0.1" /></div>
      <p class="hint">Les jours d'activité, la moitié de la dépense s'ajoute à l'objectif (400 kcal au plus), surtout en glucides.</p>
      <p v-if="error" class="hint err">{{ error }}</p>
      <div class="actions"><button type="submit" class="btn primary" :disabled="busy">Enregistrer</button></div>
    </form>
  </div>
</template>
