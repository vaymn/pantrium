<script setup lang="ts">
// The recipe's ordered steps, each optionally listing the recipe ingredients it uses (with a part
// of their quantity). Keyboard: Enter in the last step adds one, focus follows moves and deletes.
import { computed, nextTick, ref } from 'vue'
import type { Ingredient } from '../api'
import { fmtQty, unitLabel } from '../format'
import { nextKey, type EditStep } from '../recipeEditor'

const steps = defineModel<EditStep[]>({ required: true })
// `quantities`: quantity of each ingredient in the recipe as edited (the choices for the steps).
const props = defineProps<{ byId: Map<string, Ingredient>; quantities: Map<string, number> }>()

const ingName = (id: string) => props.byId.get(id)?.name ?? '?'
const unitOf = (id: string) => props.byId.get(id)?.unit ?? 'g'

const el = ref<HTMLElement | null>(null)
async function add(at = steps.value.length) {
  steps.value.splice(at, 0, { key: nextKey(), text: '', items: [] })
  await nextTick()
  el.value?.querySelectorAll('textarea')[at]?.focus()
}
function move(n: number, by: -1 | 1) {
  const to = n + by
  if (to < 0 || to >= steps.value.length) return
  const [s] = steps.value.splice(n, 1)
  steps.value.splice(to, 0, s!)
  // Keep keyboard focus on the moved step: same arrow, or the other one at either end.
  nextTick(() => {
    const btn = (d: number) => el.value?.querySelectorAll<HTMLButtonElement>(`button[data-move="${d}"]`)[to]
    const b = btn(by)
    ;(b && !b.disabled ? b : btn(-by))?.focus()
  })
}
// Deleting a step moves focus to the next step, the previous one, or the add button.
const addBtn = ref<{ $el: HTMLElement } | null>(null)
function remove(n: number) {
  steps.value.splice(n, 1)
  nextTick(() => {
    const areas = el.value?.querySelectorAll('textarea')
    ;(areas?.[Math.min(n, (areas?.length ?? 0) - 1)] ?? addBtn.value?.$el)?.focus()
  })
}
// Enter in the last step starts a new one; Shift+Enter keeps a line break.
function keydown(e: KeyboardEvent, n: number) {
  if (e.key !== 'Enter' || e.shiftKey || e.isComposing || n !== steps.value.length - 1) return
  e.preventDefault()
  add()
}

const choices = (s: EditStep) =>
  [...props.quantities.keys()].filter((id) => !s.items.some((l) => l.ingredient_id === id)).map((id) => ({ value: id, label: ingName(id) }))
const link = (s: EditStep, id: string) => id && s.items.push({ ingredient_id: id, quantity: '' })
// Recipe ingredients that no step mentions (shown once steps start listing ingredients).
const unused = computed(() =>
  steps.value.some((s) => s.items.length) ? [...props.quantities.keys()].filter((id) => !steps.value.some((s) => s.items.some((l) => l.ingredient_id === id))) : [],
)
// Links to an ingredient no longer in the recipe are kept while editing (putting it back restores
// them), shown as such, and left out when saving.
const inRecipe = (id: string) => props.quantities.has(id)
const notice = computed(() => {
  const gone = new Map<string, number[]>()
  steps.value.forEach((s, n) => s.items.forEach((l) => inRecipe(l.ingredient_id) || gone.set(l.ingredient_id, [...(gone.get(l.ingredient_id) ?? []), n + 1])))
  return gone.size
    ? [...gone].map(([id, ns]) => `${ingName(id)} n'est plus dans la recette : retiré de l'étape ${ns.join(', ')} à l'enregistrement`).join(' ; ') + '.'
    : ''
})
</script>

<template>
  <div ref="el" class="flex flex-col gap-2">
    <div v-for="(s, n) in steps" :key="s.key" class="steprow">
      <span class="stepnum num" aria-hidden="true">{{ n + 1 }}</span>
      <div class="flex min-w-0 flex-col gap-1">
        <UTextarea v-model="s.text" autoresize :rows="1" :aria-label="`Étape ${n + 1}`" class="w-full" @keydown="keydown($event, n)" />
        <div v-for="(l, k) in s.items" :key="l.ingredient_id" class="linkrow" :class="{ 'opacity-50': !inRecipe(l.ingredient_id) }">
          <span class="truncate text-sm" :class="{ 'line-through': !inRecipe(l.ingredient_id) }">{{ ingName(l.ingredient_id) }}</span>
          <UInput
            v-model="l.quantity"
            type="number"
            inputmode="decimal"
            min="0"
            step="1"
            size="sm"
            placeholder="tout"
            :title="`Vide : toute la quantité de la recette (${fmtQty(quantities.get(l.ingredient_id) ?? 0, unitOf(l.ingredient_id))})`"
            :aria-label="`Quantité de ${ingName(l.ingredient_id)} à l'étape ${n + 1}`"
          >
            <!-- Unit inside the field (as in the ingredient list): fields line up whatever the unit. -->
            <template #trailing><span class="text-xs text-muted">{{ unitLabel(unitOf(l.ingredient_id)) }}</span></template>
          </UInput>
          <UButton color="neutral" variant="ghost" size="xs" icon="i-iconoir-xmark" :aria-label="`Retirer ${ingName(l.ingredient_id)} de l'étape ${n + 1}`" @click="s.items.splice(k, 1)" />
        </div>
        <!-- Re-created after each pick (key): an uncontrolled select kept the picked id, which
             then showed raw once that ingredient left the choices. -->
        <USelect
          v-if="choices(s).length"
          :key="`${s.key}-${s.items.length}`"
          :model-value="undefined"
          :items="choices(s)"
          size="sm"
          variant="ghost"
          placeholder="+ ingrédient utilisé"
          :aria-label="`Ajouter un ingrédient à l'étape ${n + 1}`"
          class="w-fit"
          @update:model-value="(id: string) => link(s, id)"
        />
      </div>
      <div class="flex">
        <UButton color="neutral" variant="ghost" size="sm" icon="i-iconoir-nav-arrow-up" data-move="-1" :aria-label="`Monter l'étape ${n + 1}`" :disabled="n === 0" @click="move(n, -1)" />
        <UButton color="neutral" variant="ghost" size="sm" icon="i-iconoir-nav-arrow-down" data-move="1" :aria-label="`Descendre l'étape ${n + 1}`" :disabled="n === steps.length - 1" @click="move(n, 1)" />
        <UButton color="neutral" variant="ghost" size="sm" icon="i-iconoir-xmark" :aria-label="`Supprimer l'étape ${n + 1}`" @click="remove(n)" />
      </div>
    </div>
    <div><UButton ref="addBtn" variant="soft" icon="i-iconoir-plus" @click="add()">Étape</UButton></div>
    <p v-if="notice" class="text-sm text-warning" role="status">{{ notice }}</p>
    <p v-if="unused.length" class="text-sm text-muted">Pas encore utilisé dans une étape : {{ unused.map(ingName).join(', ') }}</p>
  </div>
</template>
