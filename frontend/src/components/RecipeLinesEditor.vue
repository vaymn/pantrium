<script setup lang="ts">
// The recipe's ingredient lines: a picker (the user's ingredients, reference foods, or "Créer “…”")
// and a quantity per line; a reference food also picks how it is counted.
import { computed, watch } from 'vue'
import type { Food, Ingredient } from '../api'
import { unitLabel } from '../format'
import { newLine, type Line } from '../recipeEditor'
import IngredientPicker from './IngredientPicker.vue'

const lines = defineModel<Line[]>({ required: true })
// `created`: an ingredient just created from "Créer “…”"; it fills the line it was asked from.
const props = defineProps<{ ingredients: Ingredient[]; byId: Map<string, Ingredient>; created: Ingredient | null }>()
const emit = defineEmits<{ newIngredient: [name: string] }>()

const pieceUnits = [
  { value: 'g', label: 'Au poids' },
  { value: 'piece', label: 'À la pièce' },
]
const knownFoods = computed(() => lines.value.flatMap((l) => (l.food ? [l.food] : [])))
const unitOf = (id: string) => props.byId.get(id)?.unit ?? 'g'

const add = () => lines.value.push(newLine())
if (!lines.value.length) add()
function picked(l: Line, v: string) {
  l.ingredient_id = v
  if (!v.startsWith('food:')) l.food = undefined
}
// "Créer “…”": the ingredient sheet opens over the recipe; the new ingredient fills that line.
let createFor = -1
function create(key: number, name: string) {
  createFor = key
  emit('newIngredient', name)
}
watch(
  () => props.created,
  (ing) => {
    if (!ing) return
    const line = lines.value.find((l) => l.key === createFor)
    if (line) Object.assign(line, { ingredient_id: ing.id, food: undefined })
    else lines.value.push(newLine(ing.id))
  },
)
</script>

<template>
  <div class="flex flex-col gap-2">
    <div v-for="(it, n) in lines" :key="it.key" class="flex flex-col gap-1">
      <div class="itemrow">
        <IngredientPicker
          :model-value="it.ingredient_id || undefined"
          :ingredients="ingredients"
          :known-foods="knownFoods"
          create
          :aria-label="`Ingrédient ${n + 1}`"
          @update:model-value="(v: string) => picked(it, v)"
          @food="(food: Food) => (it.food = food)"
          @create="(name: string) => create(it.key, name)"
        />
        <UInput v-model="it.quantity" type="number" inputmode="decimal" min="0" step="1" :aria-label="`Quantité de l'ingrédient ${n + 1}`">
          <template #trailing><span class="text-xs text-muted">{{ unitLabel(unitOf(it.ingredient_id)) }}</span></template>
        </UInput>
        <UButton color="neutral" variant="ghost" icon="i-iconoir-xmark" :aria-label="`Retirer l'ingrédient ${n + 1}`" @click="lines.splice(n, 1)" />
      </div>
      <!-- A reference food: how to count it; it joins the user's ingredients on save. -->
      <div v-if="it.food" class="foodrow">
        <USelect v-model="it.unit" :items="pieceUnits" size="sm" :aria-label="`Compter ${it.food.name}`" />
        <UInput
          v-if="it.unit === 'piece'"
          v-model="it.piece_grams"
          type="number"
          inputmode="decimal"
          min="0"
          size="sm"
          placeholder="poids"
          :aria-label="`Poids d'une pièce de ${it.food.name}`"
          class="w-28"
        >
          <template #trailing><span class="text-xs text-muted">g / pièce</span></template>
        </UInput>
        <span class="text-xs text-muted">ajouté à tes ingrédients à l'enregistrement</span>
      </div>
    </div>
    <div class="flex flex-wrap gap-2">
      <UButton variant="soft" icon="i-iconoir-plus" @click="add">Ingrédient</UButton>
    </div>
  </div>
</template>
