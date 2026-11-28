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
// Relative change applied server-side under lock: a stale list cannot undo portions eaten meanwhile.
const adjust = (d: Dish, delta: number) => act(d, () => api.adjustStock(d.id, delta))
</script>

<template>
  <UCard class="dishes">
    <template #header>
      <div class="flex items-center justify-between">
        <h2 class="font-bold text-highlighted">Mes plats</h2>
        <UButton variant="ghost" size="sm" icon="i-iconoir-plus" @click="emit('open', null)">Nouveau</UButton>
      </div>
    </template>
    <p v-if="!dishes.length" class="text-sm text-muted">Aucun plat. Crée un meal prep (ex. une soupe en 6 portions) ou un plat que tu refais souvent.</p>
    <div v-for="d in dishes" :key="d.id" class="dishrow" :class="{ out: !d.available }">
      <button type="button" class="info" @click="emit('open', d)">
        <b class="text-highlighted">{{ d.name }}</b>
        <span class="text-sm text-muted num">{{ r0(d.kcal) }} kcal · P {{ r1(d.protein) }} · G {{ r1(d.carbs) }} · L {{ r1(d.fat) }} / portion</span>
      </button>
      <div class="flex items-center justify-between gap-2">
        <UFieldGroup v-if="d.kind === 'batch'" size="sm">
          <UButton color="neutral" variant="soft" icon="i-iconoir-minus" :disabled="busy === d.id" :aria-label="`Une portion de moins pour ${d.name}`" @click="adjust(d, -1)" />
          <UButton color="neutral" variant="soft" class="num min-w-14 justify-center" tabindex="-1">{{ fmtPortions(d.portions_left ?? 0) }}/{{ fmtPortions(d.portions ?? 0) }}</UButton>
          <UButton color="neutral" variant="soft" icon="i-iconoir-plus" :disabled="busy === d.id" :aria-label="`Une portion de plus pour ${d.name}`" @click="adjust(d, 1)" />
        </UFieldGroup>
        <UBadge v-else color="neutral" variant="soft">récurrent</UBadge>
        <UButton size="sm" :disabled="!d.available || busy === d.id" @click="eat(d)">Manger</UButton>
      </div>
    </div>
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
  </UCard>
</template>
