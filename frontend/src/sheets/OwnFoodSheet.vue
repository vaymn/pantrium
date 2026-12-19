<script setup lang="ts">
// One of the user's own foods: a food the reference table lacks. Recipes copy its values when they
// use it, so changing or deleting it here never changes a recipe.
import Sheet from './Sheet.vue'
import { computed, reactive } from 'vue'
import { api, type OwnFood, type Unit } from '../api'
import { num, valid } from '../numbers'
import { useDeleteConfirm, useSubmit } from '../composables/submit'

const props = defineProps<{ food: OwnFood | null }>()
const emit = defineEmits<{ close: []; saved: [] }>()

const cur = props.food
const f = reactive({
  name: cur?.name ?? '',
  kcal: (cur?.kcal ?? '') as number | '',
  protein: (cur?.protein ?? '') as number | '',
  carbs: (cur?.carbs ?? '') as number | '',
  fat: (cur?.fat ?? '') as number | '',
  unit: (cur?.unit ?? 'g') as Unit,
})
const unitItems = [
  { value: 'g', label: 'Au poids : valeurs pour 100 g' },
  { value: 'piece', label: 'À la pièce : valeurs par pièce' },
]
const hint = computed(() => (f.unit === 'piece' ? 'Valeurs pour une pièce (une barre, un pot…).' : "Valeurs pour 100 g (voir l'étiquette)."))
const { busy, error, run: submit } = useSubmit()
const { armed: confirmDelete, confirm } = useDeleteConfirm()
const run = (action: () => Promise<unknown>) => submit(action, () => emit('saved'))

function save() {
  const [kcal, protein, carbs, fat] = [f.kcal, f.protein, f.carbs, f.fat].map(num)
  if (!f.name.trim()) return void (error.value = "Donne un nom à l'aliment.")
  if (![kcal, protein, carbs, fat].every(valid))
    return void (error.value = `Renseigne les valeurs ${f.unit === 'piece' ? 'par pièce' : 'pour 100 g'} (nombres positifs).`)
  const body = { name: f.name, unit: f.unit, kcal: kcal!, protein: protein!, carbs: carbs!, fat: fat! }
  run(() => (cur ? api.updateOwnFood(cur.id, body) : api.createOwnFood(body)))
}

function remove() {
  if (!cur) return
  return confirm(() => run(() => api.deleteOwnFood(cur.id)))
}
</script>

<template>
  <Sheet :title="cur ? 'Modifier l\'aliment' : 'Nouvel aliment'" :description="hint" @close="emit('close')" @submit="save">
    <UFormField label="Nom"><UInput v-model="f.name" maxlength="80" placeholder="ex. Skyr nature de la marque X" class="w-full" /></UFormField>
    <UFormField label="Compté"><USelect v-model="f.unit" :items="unitItems" class="w-full" /></UFormField>
    <UAlert
      v-if="cur && f.unit !== cur.unit"
      color="warning"
      variant="soft"
      icon="i-iconoir-warning-triangle"
      :title="f.unit === 'piece' ? 'Saisis les valeurs pour une pièce.' : 'Saisis les valeurs pour 100 g.'"
      description="Les valeurs ci-dessous étaient celles de l'ancienne unité."
    />
    <div class="grid grid-cols-2 gap-3 sm:grid-cols-4">
      <UFormField label="kcal"><UInput v-model="f.kcal" type="number" inputmode="decimal" min="0" class="w-full" /></UFormField>
      <UFormField label="Protéines g"><UInput v-model="f.protein" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
      <UFormField label="Glucides g"><UInput v-model="f.carbs" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
      <UFormField label="Lipides g"><UInput v-model="f.fat" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
    </div>
    <p v-if="cur" class="text-sm text-muted">Les recettes qui l'utilisent gardent leurs valeurs : reprends-les depuis la recette si besoin.</p>
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    <template #actions="{ form }">
      <UButton v-if="cur" color="error" variant="soft" icon="i-iconoir-trash" :loading="busy" @click="remove">{{ confirmDelete ? 'Confirmer' : 'Supprimer' }}</UButton>
      <UButton type="submit" :form="form" :loading="busy">Enregistrer</UButton>
    </template>
  </Sheet>
</template>
