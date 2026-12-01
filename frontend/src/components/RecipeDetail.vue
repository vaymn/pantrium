<script setup lang="ts">
// Read-only recipe card: quantities and macros for a chosen number of portions (nothing is saved),
// steps, remarks; "Je cuisine" cooks that many portions.
import CookingMode from '../components/CookingMode.vue'
import Sheet from '../sheets/Sheet.vue'
import { forgetCooking } from '../cooking'
import { computed, ref, watch } from 'vue'
import { api, type Dish, type Ingredient, type Recipe } from '../api'
import { fmt, fmt1, fmtPortions, fmtQty } from '../format'

const props = defineProps<{ recipe: Recipe; ingredients: Ingredient[] }>()
const emit = defineEmits<{ close: []; edit: []; cooked: [dish: Dish]; duplicated: [copy: Recipe] }>()

const portions = ref<number | ''>(props.recipe.portions)
const valid = computed(() => typeof portions.value === 'number' && portions.value > 0 && (portions.value * 2) % 1 === 0)
// Factor applied to every quantity; the recipe's own portions while the field is invalid.
const factor = computed(() => (valid.value ? (portions.value as number) / props.recipe.portions : 1))
const changed = computed(() => portions.value !== props.recipe.portions)
// Whole quantity of each ingredient in the recipe, for step ingredients without a partial one.
const whole = computed(() => {
  const m = new Map<string, number>()
  for (const it of props.recipe.items) m.set(it.ingredient_id, (m.get(it.ingredient_id) ?? 0) + it.quantity)
  return m
})
const units = computed(() => new Map(props.recipe.items.map((i) => [i.ingredient_id, i.unit])))
// Display quantity for the chosen portions, in the ingredient's unit; null = the recipe's whole quantity.
const qty = (id: string, quantity: number | null) => fmtQty((quantity ?? whole.value.get(id) ?? 0) * factor.value, units.value.get(id) ?? 'g')
const cooking = ref(false)
// An invalid portion count closes the cooking mode (it does not come back by itself).
watch(valid, (v) => v || (cooking.value = false))
const total = computed(() => {
  const t = props.recipe.total
  const k = factor.value
  return { kcal: t.kcal * k, protein: t.protein * k, carbs: t.carbs * k, fat: t.fat * k }
})
const step = (by: number) => {
  const p = typeof portions.value === 'number' ? portions.value : props.recipe.portions
  portions.value = Math.max(0.5, Math.round((p + by) * 2) / 2)
}

const busy = ref(false)
const error = ref('')
const copying = ref(false)
async function duplicate() {
  if (busy.value || copying.value) return
  copying.value = true
  error.value = ''
  try {
    emit('duplicated', await api.duplicateRecipe(props.recipe.id))
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec, réessaie.'
  } finally {
    copying.value = false
  }
}
async function cook() {
  // Enter in the portions field submits too: guard against a second cook and an empty recipe.
  if (busy.value || copying.value || !props.recipe.items.length) return
  if (!valid.value) return void (error.value = 'Le nombre de portions doit être positif, par demi-portion.')
  busy.value = true
  error.value = ''
  try {
    const p = portions.value as number
    const dish = await api.cookRecipe(props.recipe.id, { scale: p / props.recipe.portions, portions: p })
    forgetCooking(props.recipe.id)
    emit('cooked', dish)
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec, réessaie.'
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <Sheet :title="recipe.name" @close="emit('close')" @submit="cook">
    <UFormField :error="valid ? false : 'Un nombre positif de portions, par demi-portion.'">
    <div class="flex flex-wrap items-center gap-2">
      <UFieldGroup role="group" aria-label="Portions affichées">
        <UButton color="neutral" variant="soft" icon="i-iconoir-minus" aria-label="Moins de portions" :disabled="valid && (portions as number) <= 0.5" @click="step(-0.5)" />
        <UInput v-model.number="portions" type="number" inputmode="decimal" min="0.5" step="0.5" aria-label="Portions" class="w-20" :ui="{ base: 'text-center num' }" />
        <UButton color="neutral" variant="soft" icon="i-iconoir-plus" aria-label="Plus de portions" @click="step(0.5)" />
      </UFieldGroup>
      <span class="text-sm text-muted">portions</span>
      <UButton v-if="changed" variant="link" color="neutral" size="sm" icon="i-iconoir-undo" @click="portions = recipe.portions">Revenir à {{ fmtPortions(recipe.portions) }}</UButton>
    </div>
    </UFormField>

    <p class="text-sm text-muted num">
      Total : {{ fmt(total.kcal) }} kcal · P {{ fmt1(total.protein) }} · G {{ fmt1(total.carbs) }} · L {{ fmt1(total.fat) }} g<br />
      Par portion : {{ fmt(recipe.per_portion.kcal) }} kcal · P {{ fmt1(recipe.per_portion.protein) }} · G {{ fmt1(recipe.per_portion.carbs) }} · L {{ fmt1(recipe.per_portion.fat) }} g
    </p>

    <section>
      <h3 class="mb-1 font-semibold text-highlighted">Ingrédients</h3>
      <p v-if="!recipe.items.length" class="text-sm text-muted">Aucun ingrédient.</p>
      <ul class="flex flex-col text-sm">
        <li v-for="(it, n) in recipe.items" :key="n" class="qtyrow">
          <span>{{ it.ingredient }}</span>
          <span class="num text-right font-semibold">{{ qty(it.ingredient_id, it.quantity) }}</span>
        </li>
      </ul>
    </section>

    <section v-if="recipe.steps.length">
      <h3 class="mb-1 font-semibold text-highlighted">Étapes</h3>
      <ol class="flex list-decimal flex-col gap-1 ps-6 text-sm">
        <li v-for="(s, n) in recipe.steps" :key="n">
          <span class="whitespace-pre-line">{{ s.text }}</span>
          <span v-if="s.items.length" class="stepitems">{{ s.items.map((i) => `${i.ingredient} ${fmtQty((i.quantity ?? whole.get(i.ingredient_id) ?? 0) * factor, i.unit)}`).join(' · ') }}</span>
        </li>
      </ol>
    </section>

    <section v-if="recipe.description">
      <h3 class="mb-1 font-semibold text-highlighted">Remarques</h3>
      <p class="whitespace-pre-line text-sm text-muted">{{ recipe.description }}</p>
    </section>

    <UButton v-if="recipe.steps.length" variant="soft" size="lg" icon="i-iconoir-play" class="self-start" :disabled="!valid" @click="cooking = true">Cuisiner pas à pas</UButton>
    <CookingMode
      v-if="cooking"
      :recipe="recipe"
      :portions="portions as number"
      :qty="qty"
      :can-cook="recipe.items.length > 0"
      :busy="busy"
      :error="error"
      @close="cooking = false"
      @cook="cook"
    />
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    <template #actions="{ form }">
      <UButton color="neutral" variant="ghost" icon="i-iconoir-copy" :loading="copying" :disabled="busy" @click="duplicate">Dupliquer</UButton>
      <UButton color="neutral" variant="soft" icon="i-iconoir-edit-pencil" @click="emit('edit')">Modifier</UButton>
      <UButton type="submit" :form="form" icon="i-iconoir-fire-flame" :loading="busy" :disabled="!recipe.items.length || !valid">{{ valid ? `Je cuisine ${fmtPortions(portions as number)} portions` : 'Je cuisine' }}</UButton>
    </template>
  </Sheet>
</template>
