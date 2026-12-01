<script setup lang="ts">
// The Plats tab: every dish, its stock managed here. A meal eaten from here is for today.
import { ref, watch } from 'vue'
import { api, type Dish } from '../api'
import DishList from '../components/DishList.vue'
import { changed, revision } from '../composables/revision'
import { useSheet } from '../composables/sheets'
import { resetTab } from '../composables/tabs'
import { now } from '../composables/today'
import AddMealSheet from '../sheets/AddMealSheet.vue'
import DishSheet from '../sheets/DishSheet.vue'

const dishes = ref<Dish[]>([])
const error = ref('')
async function load() {
  try {
    dishes.value = await api.dishes()
    error.value = ''
  } catch {
    error.value = "Impossible de joindre l'API."
  }
}
watch(revision, load, { immediate: true })

// undefined = closed, null = new dish
const dishOpen = useSheet<Dish | null | undefined>(undefined)
const eating = useSheet<Dish | null>(null)
function eat(d: Dish) {
  // The meal goes to today, not to the day last viewed: the Jour tab then reopens on today.
  resetTab('day')
  eating.value = d
}
function saved() {
  dishOpen.value = undefined
  eating.value = null
  changed()
}
</script>

<template>
  <section class="mx-auto flex w-full max-w-2xl flex-col gap-4">
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    <DishList manage :dishes="dishes" @changed="changed" @open="(d) => (dishOpen = d)" @eat="eat" />
  </section>
  <AddMealSheet v-if="eating" :day="now" :dishes="dishes" :dish="eating" @close="eating = null" @saved="saved" />
  <DishSheet v-if="dishOpen !== undefined" :key="dishOpen?.id ?? 'new'" :dish="dishOpen" @close="dishOpen = undefined" @saved="saved" />
</template>
