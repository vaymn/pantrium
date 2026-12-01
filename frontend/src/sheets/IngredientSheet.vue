<script setup lang="ts">
import Sheet from './Sheet.vue'
import { computed, reactive, ref } from 'vue'
import { api, type Ingredient, type Unit } from '../api'
import { num, valid } from '../numbers'

const props = defineProps<{ ingredient: Ingredient | null }>()
const emit = defineEmits<{ close: []; saved: [ingredient: Ingredient | null] }>()

const ing = props.ingredient
const f = reactive({
  name: ing?.name ?? '',
  kcal: (ing?.kcal ?? '') as number | '',
  protein: (ing?.protein ?? '') as number | '',
  carbs: (ing?.carbs ?? '') as number | '',
  fat: (ing?.fat ?? '') as number | '',
  unit: (ing?.unit ?? 'g') as Unit,
})
const unitItems = [
  { value: 'g', label: 'Au poids : valeurs pour 100 g' },
  { value: 'piece', label: 'À la pièce : valeurs par pièce' },
]
const hint = computed(() => (f.unit === 'piece' ? 'Valeurs pour une pièce (un œuf, un oignon, une gousse…).' : "Valeurs pour 100 g (voir l'étiquette)."))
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
  if (!f.name.trim()) return void (error.value = "Donne un nom à l'ingrédient.")
  if (![kcal, protein, carbs, fat].every(valid))
    return void (error.value = `Renseigne les valeurs ${f.unit === 'piece' ? 'par pièce' : 'pour 100 g'} (nombres positifs).`)
  const body = { name: f.name, unit: f.unit, kcal, protein, carbs, fat }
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
  <Sheet :title="ing ? 'Modifier l\'ingrédient' : 'Nouvel ingrédient'" :description="hint" @close="emit('close')" @submit="save">
    <UFormField label="Nom"><UInput v-model="f.name" maxlength="80" placeholder="ex. Riz basmati cru" class="w-full" /></UFormField>
    <UFormField label="Compté" :hint="ing ? 'non modifiable si une recette l\'utilise' : undefined">
      <USelect v-model="f.unit" :items="unitItems" class="w-full" />
    </UFormField>
    <UAlert
      v-if="ing && f.unit !== ing.unit"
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
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    <template #actions="{ form }">
      <UButton v-if="ing" color="error" variant="soft" icon="i-iconoir-trash" :loading="busy" @click="remove">{{ confirmDelete ? 'Confirmer' : 'Supprimer' }}</UButton>
      <UButton type="submit" :form="form" :loading="busy">Enregistrer</UButton>
    </template>
  </Sheet>
</template>
