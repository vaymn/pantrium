<script setup lang="ts">
import Sheet from './Sheet.vue'
import { reactive, ref } from 'vue'
import { api, type Ingredient } from '../api'
import { isBlank, num, valid } from '../numbers'

const props = defineProps<{ ingredient: Ingredient | null }>()
const emit = defineEmits<{ close: []; saved: [ingredient: Ingredient | null] }>()

const ing = props.ingredient
const f = reactive({
  name: ing?.name ?? '',
  kcal: (ing?.kcal ?? '') as number | '',
  protein: (ing?.protein ?? '') as number | '',
  carbs: (ing?.carbs ?? '') as number | '',
  fat: (ing?.fat ?? '') as number | '',
  piece_g: (ing?.piece_g ?? '') as number | '',
})
const error = ref('')
const busy = ref(false)
const confirmDelete = ref(false)

async function run(action: () => Promise<Ingredient | null>) {
  busy.value = true
  error.value = ''
  try {
    emit('saved', await action())
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec, réessaie.'
  } finally {
    busy.value = false
  }
}

function save() {
  const [kcal, protein, carbs, fat] = [f.kcal, f.protein, f.carbs, f.fat].map(num)
  const piece_g = isBlank(f.piece_g) ? null : num(f.piece_g)
  if (!f.name.trim()) return void (error.value = "Donne un nom à l'ingrédient.")
  if (![kcal, protein, carbs, fat].every(valid)) return void (error.value = 'Renseigne les valeurs pour 100 g (nombres positifs).')
  if (piece_g !== null && !(piece_g > 0)) return void (error.value = "Le poids d'une pièce doit être positif.")
  const body = { name: f.name, kcal, protein, carbs, fat, piece_g }
  run(() => (ing ? api.updateIngredient(ing.id, body) : api.createIngredient(body)))
}

function remove() {
  if (!ing) return
  if (!confirmDelete.value) {
    confirmDelete.value = true
    setTimeout(() => (confirmDelete.value = false), 3000)
    return
  }
  run(async () => {
    await api.deleteIngredient(ing.id)
    return null
  })
}
</script>

<template>
  <Sheet :title="ing ? 'Modifier l\'ingrédient' : 'Nouvel ingrédient'" description="Valeurs pour 100 g (voir l'étiquette)." @close="emit('close')" @submit="save">
    <UFormField label="Nom"><UInput v-model="f.name" maxlength="80" placeholder="ex. Riz basmati cru" class="w-full" /></UFormField>
    <div class="grid grid-cols-2 gap-3 sm:grid-cols-4">
      <UFormField label="kcal"><UInput v-model="f.kcal" type="number" inputmode="decimal" min="0" class="w-full" /></UFormField>
      <UFormField label="Protéines g"><UInput v-model="f.protein" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
      <UFormField label="Glucides g"><UInput v-model="f.carbs" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
      <UFormField label="Lipides g"><UInput v-model="f.fat" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
    </div>
    <UFormField label="Poids d'une pièce (g), facultatif"><UInput v-model="f.piece_g" type="number" inputmode="decimal" min="0" placeholder="ex. 60 pour un œuf" class="w-full" /></UFormField>
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    <template #actions="{ form }">
      <UButton v-if="ing" color="error" variant="soft" icon="i-iconoir-trash" :loading="busy" @click="remove">{{ confirmDelete ? 'Confirmer' : 'Supprimer' }}</UButton>
      <UButton type="submit" :form="form" :loading="busy">Enregistrer</UButton>
    </template>
  </Sheet>
</template>
