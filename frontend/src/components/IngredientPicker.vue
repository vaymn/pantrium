<script setup lang="ts">
// One search field for an ingredient: the user's ingredients, reference foods (Ciqual, searched
// on the server as one types) and "Créer “…”". Values: an ingredient id, or `food:<code>`.
import { computed, ref, watch } from 'vue'
import { api, type Food, type Ingredient } from '../api'
import { fmt } from '../format'

const props = withDefaults(
  defineProps<{
    modelValue?: string
    /** The user's ingredients; none: foods only. */
    ingredients?: Ingredient[]
    /** Foods picked earlier and not saved yet, so their label still shows. */
    knownFoods?: Food[]
    create?: boolean
    placeholder?: string
    ariaLabel?: string
  }>(),
  { modelValue: undefined, ingredients: () => [], knownFoods: () => [], create: false, placeholder: 'Chercher un ingrédient…', ariaLabel: undefined },
)
const emit = defineEmits<{ 'update:modelValue': [value: string]; food: [food: Food]; create: [name: string] }>()

const term = ref('')
const foods = ref<Food[]>([])
const source = ref<string | null>(null)
const loading = ref(false)
const seen = new Map<number, Food>()

// Same idea as the server's normalize_name: case and accents ignored.
const key = (s: string) =>
  s.normalize('NFD').replace(/[̀-ͯ]/g, '').replace(/œ/g, 'oe').replace(/æ/g, 'ae').toLowerCase().trim()

let timer: ReturnType<typeof setTimeout> | undefined
let seq = 0
watch(term, (t) => {
  clearTimeout(timer)
  if (key(t).length < 2) {
    seq++ // a search still running must not bring results back
    loading.value = false
    foods.value = []
    return
  }
  timer = setTimeout(async () => {
    const mine = ++seq
    loading.value = true
    try {
      const r = await api.searchFoods(t, 15)
      if (mine !== seq) return
      r.foods.forEach((f) => seen.set(f.id, f))
      foods.value = r.foods
      source.value = r.source
    } catch {
      if (mine === seq) foods.value = []
    } finally {
      if (mine === seq) loading.value = false
    }
  }, 200)
})

type Item = { value: string; label: string; description?: string } | { type: 'label'; label: string }
const items = computed<Item[][]>(() => {
  const words = key(term.value).split(/\s+/).filter(Boolean)
  const mine = props.ingredients
    .filter((i) => words.every((w) => key(i.name).includes(w)))
    .map((i) => ({ value: i.id, label: i.name }))
  const ref_ = foods.value
    .map((f) => ({ value: `food:${f.id}`, label: f.name, description: `${f.group} · ${fmt(f.kcal)} kcal / 100 g` }))
  // The current value must stay among the items for its label to show.
  const cur = props.modelValue
  if (cur?.startsWith('food:') && !ref_.some((i) => i.value === cur)) {
    const f = seen.get(Number(cur.slice(5))) ?? props.knownFoods.find((k) => `food:${k.id}` === cur)
    if (f) ref_.push({ value: cur, label: f.name, description: f.group })
  }
  const groups: Item[][] = []
  if (props.ingredients.length) groups.push(mine)
  if (ref_.length) groups.push([{ type: 'label', label: `Aliments de référence · ${source.value ?? 'Ciqual'}` }, ...ref_])
  return groups
})

function pick(v: string) {
  if (v?.startsWith('food:')) {
    const f = seen.get(Number(v.slice(5))) ?? props.knownFoods.find((k) => k.id === Number(v.slice(5)))
    if (f) emit('food', f)
  }
  emit('update:modelValue', v)
}
</script>

<template>
  <USelectMenu
    :model-value="modelValue"
    v-model:search-term="term"
    :items="items"
    value-key="value"
    ignore-filter
    :loading="loading"
    :create-item="create ? { position: 'bottom', when: 'always' } : false"
    :placeholder="placeholder"
    :search-input="{ placeholder: 'Nom (riz, œuf, carotte…)' }"
    :aria-label="ariaLabel"
    class="w-full"
    :ui="{ content: 'min-w-72', itemDescription: 'truncate' }"
    @update:model-value="pick"
    @create="(name: string) => emit('create', name)"
  >
    <template #empty>{{ key(term).length < 2 ? 'Tape au moins 2 lettres.' : 'Aucun résultat.' }}</template>
  </USelectMenu>
</template>
