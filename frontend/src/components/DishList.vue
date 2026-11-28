<script setup lang="ts">
import { ref } from 'vue'
import { api, type Dish } from '../api'
import { fmtPortions, r0, r1, slotNow } from '../format'

const props = defineProps<{ dishes: Dish[]; day: string }>()
const emit = defineEmits<{ changed: []; open: [dish: Dish | null] }>()

const busy = ref<string | null>(null)
const error = ref('')

async function act(d: Dish, action: () => Promise<unknown>) {
  if (busy.value) return
  busy.value = d.id
  error.value = ''
  try {
    await action()
    emit('changed')
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec, réessaie.'
  } finally {
    busy.value = null
  }
}

const eat = (d: Dish) => act(d, () => api.eatDish(d.id, { day: props.day, slot: d.default_slot ?? slotNow() }))
const adjust = (d: Dish, delta: number) => {
  const next = Math.min(d.portions ?? 0, Math.max(0, (d.portions_left ?? 0) + delta))
  if (next !== d.portions_left) act(d, () => api.updateDish(d.id, { portions_left: next }))
}
</script>

<template>
  <section class="card dishes">
    <div class="week-head">
      <h2>Mes plats</h2>
      <button type="button" class="linkbtn" @click="emit('open', null)">+ Nouveau</button>
    </div>
    <p v-if="!dishes.length" class="hint">Aucun plat. Crée un meal prep (ex. une soupe en 6 portions) ou un plat que tu refais souvent.</p>
    <div v-for="d in dishes" :key="d.id" class="dishrow" :class="{ out: !d.available }">
      <button type="button" class="info" @click="emit('open', d)">
        <b>{{ d.name }}</b>
        <span class="num">{{ r0(d.kcal) }} kcal · P {{ r1(d.protein) }} · G {{ r1(d.carbs) }} · L {{ r1(d.fat) }} / portion</span>
      </button>
      <div class="dishact">
        <div v-if="d.kind === 'batch'" class="stepper">
          <button type="button" :disabled="busy === d.id" :aria-label="`Une portion de moins pour ${d.name}`" @click="adjust(d, -1)">−</button>
          <output class="num">{{ fmtPortions(d.portions_left ?? 0) }}/{{ fmtPortions(d.portions ?? 0) }}</output>
          <button type="button" :disabled="busy === d.id" :aria-label="`Une portion de plus pour ${d.name}`" @click="adjust(d, 1)">+</button>
        </div>
        <span v-else class="tag">récurrent</span>
        <button type="button" class="btn small" :disabled="!d.available || busy === d.id" @click="eat(d)">Manger</button>
      </div>
    </div>
    <p v-if="error" class="hint err">{{ error }}</p>
  </section>
</template>
