<script setup lang="ts">
// The recipe's ordered steps, each optionally listing the recipe lines it uses (with a part of
// their quantity). Keyboard: Enter in the last step adds one, focus follows moves and deletes.
import { computed, nextTick, ref } from 'vue'
import { fmtQty, unitLabel } from '../format'
import { num } from '../numbers'
import { nextKey, type EditStep, type Line } from '../recipeEditor'

const steps = defineModel<EditStep[]>({ required: true })
// The recipe's lines as edited (the choices for the steps), by key.
const props = defineProps<{ lines: Line[] }>()
const byKey = computed(() => new Map(props.lines.map((l) => [l.key, l])))
// Lines removed while editing keep their name for the notice below.
const seen = new Map<number, string>()
const ingName = (k: number) => {
  const l = byKey.value.get(k)
  if (l?.name.trim()) seen.set(k, l.name.trim())
  return l?.name.trim() || seen.get(k) || '?'
}
const unitOf = (k: number) => byKey.value.get(k)?.unit ?? 'g'
const quantityOf = (k: number) => (num(byKey.value.get(k)?.quantity) > 0 ? num(byKey.value.get(k)?.quantity) : 0)
// Lines that can be used: named ones.
const usable = computed(() => props.lines.filter((l) => l.name.trim()).map((l) => l.key))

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
  usable.value.filter((k) => !s.items.some((l) => l.line === k)).map((k) => ({ value: k, label: ingName(k) }))
const link = (s: EditStep, k: number) => k !== undefined && s.items.push({ line: k, quantity: '' })
// Recipe lines that no step mentions (shown once steps start listing lines).
const unused = computed(() =>
  steps.value.some((s) => s.items.length) ? usable.value.filter((k) => !steps.value.some((s) => s.items.some((l) => l.line === k))) : [],
)
// Links to a line no longer in the recipe are shown as such and left out when saving.
const inRecipe = (k: number) => byKey.value.has(k)
const notice = computed(() => {
  const gone = new Map<number, number[]>()
  steps.value.forEach((s, n) => s.items.forEach((l) => inRecipe(l.line) || gone.set(l.line, [...(gone.get(l.line) ?? []), n + 1])))
  return gone.size
    ? [...gone].map(([k, ns]) => `${ingName(k)} n'est plus dans la recette : retiré de l'étape ${ns.join(', ')} à l'enregistrement`).join(' ; ') + '.'
    : ''
})
</script>

<template>
  <div ref="el" class="flex flex-col gap-2">
    <div v-for="(s, n) in steps" :key="s.key" class="steprow">
      <span class="stepnum num" aria-hidden="true">{{ n + 1 }}</span>
      <div class="flex min-w-0 flex-col gap-1">
        <UTextarea v-model="s.text" autoresize :rows="1" :aria-label="`Étape ${n + 1}`" class="w-full" @keydown="keydown($event, n)" />
        <div v-for="(l, k) in s.items" :key="l.line" class="linkrow" :class="{ 'opacity-50': !inRecipe(l.line) }">
          <span class="truncate text-sm" :class="{ 'line-through': !inRecipe(l.line) }">{{ ingName(l.line) }}</span>
          <UInput
            v-model="l.quantity"
            type="number"
            inputmode="decimal"
            min="0"
            step="1"
            size="sm"
            placeholder="tout"
            :title="`Vide : toute la quantité de la recette (${fmtQty(quantityOf(l.line), unitOf(l.line))})`"
            :aria-label="`Quantité de ${ingName(l.line)} à l'étape ${n + 1}`"
          >
            <!-- Unit inside the field (as in the ingredient list): fields line up whatever the unit. -->
            <template #trailing><span class="text-xs text-muted">{{ unitLabel(unitOf(l.line)) }}</span></template>
          </UInput>
          <UButton color="neutral" variant="ghost" size="xs" icon="i-iconoir-xmark" :aria-label="`Retirer ${ingName(l.line)} de l'étape ${n + 1}`" @click="s.items.splice(k, 1)" />
        </div>
        <!-- Re-created after each pick (key): an uncontrolled select kept the picked id, which
             then showed raw once that line left the choices. -->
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
          @update:model-value="(k: number) => link(s, k)"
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
