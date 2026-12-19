<script setup lang="ts">
// One search field for a recipe line: the user's own foods and the reference foods (Ciqual), both
// searched on the server as one types, and "Créer “…”" to type the values by hand.
import { computed, ref, watch } from 'vue'
import { api, type Food, type OwnFood } from '../api'
import { fmt, perLabel } from '../format'

withDefaults(defineProps<{ placeholder?: string; ariaLabel?: string }>(), { placeholder: 'Chercher un aliment…', ariaLabel: undefined })
const emit = defineEmits<{ food: [food: Food]; own: [food: OwnFood]; create: [name: string] }>()

const term = ref('')
const foods = ref<Food[]>([])
const own = ref<OwnFood[]>([])
const source = ref<string | null>(null)
const loading = ref(false)
// Every result shown, by value: picking closes the list, which clears the search (and the results)
// before the pick is handled.
const seen = new Map<string, { food: Food } | { own: OwnFood }>()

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
    own.value = []
    return
  }
  timer = setTimeout(async () => {
    const mine = ++seq
    loading.value = true
    try {
      const r = await api.searchFoods(t, 15)
      if (mine !== seq) return
      foods.value = r.foods
      own.value = r.own
      r.foods.forEach((f) => seen.set(`food:${f.id}`, { food: f }))
      r.own.forEach((f) => seen.set(`own:${f.id}`, { own: f }))
      source.value = r.source
    } catch {
      if (mine === seq) foods.value = own.value = []
    } finally {
      if (mine === seq) loading.value = false
    }
  }, 200)
})

type Item = { value: string; label: string; description?: string } | { type: 'label'; label: string }
const items = computed<Item[][]>(() => {
  const groups: Item[][] = []
  if (own.value.length)
    groups.push([
      { type: 'label', label: 'Mes aliments' },
      ...own.value.map((f) => ({ value: `own:${f.id}`, label: f.name, description: `${fmt(f.kcal)} kcal / ${perLabel(f.unit)}` })),
    ])
  if (foods.value.length)
    groups.push([
      { type: 'label', label: `Aliments de référence · ${source.value ?? 'Ciqual'}` },
      ...foods.value.map((f) => ({ value: `food:${f.id}`, label: f.name, description: `${f.group} · ${fmt(f.kcal)} kcal / 100 g` })),
    ])
  return groups
})

function pick(v: string) {
  const hit = seen.get(v)
  if (hit && 'food' in hit) emit('food', hit.food)
  else if (hit) emit('own', hit.own)
}
</script>

<template>
  <USelectMenu
    :model-value="undefined"
    v-model:search-term="term"
    :items="items"
    value-key="value"
    ignore-filter
    :loading="loading"
    :create-item="{ position: 'bottom', when: 'always' }"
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
