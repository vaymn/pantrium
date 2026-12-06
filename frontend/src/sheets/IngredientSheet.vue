<script setup lang="ts">
import Sheet from './Sheet.vue'
import { computed, reactive, ref } from 'vue'
import IngredientPicker from '../components/IngredientPicker.vue'
import { api, type Food, type Ingredient, type Unit } from '../api'
import { fmt1 } from '../format'
import { num, valid } from '../numbers'

// `name`: prefill of a new ingredient (typed in the recipe editor).
const props = defineProps<{ ingredient: Ingredient | null; name?: string }>()
const emit = defineEmits<{ close: []; saved: [ingredient: Ingredient | null] }>()

const ing = props.ingredient
const f = reactive({
  name: ing?.name ?? props.name ?? '',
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
// Values filled from a reference food; kept linked to it unless edited by hand.
const food = ref<Food | null>(null)
const fromFood = ref(false)
const pieceGrams = ref<number | ''>('')
function fill() {
  const fd = food.value
  if (!fd) return
  const k = f.unit === 'piece' ? num(pieceGrams.value) / 100 : 1
  if (!(k > 0)) return
  const r = (v: number) => Math.round(v * k * 10) / 10
  Object.assign(f, { kcal: Math.round(fd.kcal * k), protein: r(fd.protein), carbs: r(fd.carbs), fat: r(fd.fat) })
  fromFood.value = true
}
function pickFood(fd: Food) {
  food.value = fd
  if (!f.name.trim()) f.name = fd.name
  fill()
}
const refresh = () => ing && run(() => api.refreshIngredientFromFood(ing.id))
const edited = () => (fromFood.value = false)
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
  if (!ing && food.value && fromFood.value) {
    if (f.unit === 'piece' && !(num(pieceGrams.value) > 0)) return void (error.value = "Indique le poids d'une pièce en grammes.")
    const fd = food.value
    return void run(() =>
      api.createIngredientFromFood({ food_id: fd.id, name: f.name, unit: f.unit, ...(f.unit === 'piece' ? { piece_grams: num(pieceGrams.value) } : {}) }),
    )
  }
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
    <UFormField label="Remplir depuis les aliments de référence" hint="facultatif">
      <IngredientPicker placeholder="Chercher (riz, œuf, carotte…)" aria-label="Aliment de référence" @food="pickFood" />
    </UFormField>
    <p v-if="ing?.food" class="flex flex-wrap items-center gap-2 text-sm text-muted">
      Valeurs venues de : {{ ing.food.name }}<template v-if="ing.piece_grams"> ({{ fmt1(ing.piece_grams) }} g la pièce)</template>
      <UButton size="xs" variant="soft" icon="i-iconoir-refresh" :loading="busy" @click="refresh">Reprendre ces valeurs</UButton>
    </p>
    <UFormField label="Nom"><UInput v-model="f.name" maxlength="80" placeholder="ex. Riz basmati cru" class="w-full" /></UFormField>
    <UFormField label="Compté" :hint="ing ? 'non modifiable si une recette l\'utilise' : undefined">
      <USelect v-model="f.unit" :items="unitItems" class="w-full" @update:model-value="fill" />
    </UFormField>
    <UFormField v-if="food && f.unit === 'piece'" label="Poids d'une pièce" :hint="food.name">
      <UInput v-model="pieceGrams" type="number" inputmode="decimal" min="0" class="w-full" @update:model-value="fill">
        <template #trailing><span class="text-xs text-muted">g</span></template>
      </UInput>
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
      <UFormField label="kcal"><UInput v-model="f.kcal" @input="edited" type="number" inputmode="decimal" min="0" class="w-full" /></UFormField>
      <UFormField label="Protéines g"><UInput v-model="f.protein" @input="edited" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
      <UFormField label="Glucides g"><UInput v-model="f.carbs" @input="edited" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
      <UFormField label="Lipides g"><UInput v-model="f.fat" @input="edited" type="number" inputmode="decimal" min="0" step="0.1" class="w-full" /></UFormField>
    </div>
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    <template #actions="{ form }">
      <UButton v-if="ing" color="error" variant="soft" icon="i-iconoir-trash" :loading="busy" @click="remove">{{ confirmDelete ? 'Confirmer' : 'Supprimer' }}</UButton>
      <UButton type="submit" :form="form" :loading="busy">Enregistrer</UButton>
    </template>
  </Sheet>
</template>
