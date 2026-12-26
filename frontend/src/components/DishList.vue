<script setup lang="ts">
// Prepared dishes. Two modes:
// - day view (`manage` false): a quick list to eat from, three dishes tall and scrolling beyond,
//   stock shown read-only, a link to the Plats tab;
// - Plats tab (`manage` true): every dish, stock adjustable, create / edit.
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { api, type Dish } from '../api'
import { deletedIn, fmt, fmt1, fmtPortions } from '../format'

const props = defineProps<{ dishes: Dish[]; manage?: boolean }>()
// `eat` opens the add-meal form with the dish preselected (the user checks the slot, then saves).
const emit = defineEmits<{ changed: []; open: [dish: Dish | null]; eat: [dish: Dish]; manage: [] }>()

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

// Relative change applied server-side under lock: a stale list cannot undo portions eaten meanwhile.
const adjust = (d: Dish, delta: number) => act(d, () => api.adjustStock(d.id, delta))
const stock = (d: Dish) => `${fmtPortions(d.portions_left ?? 0)}/${fmtPortions(d.portions ?? 0)}`

// Day view: the list is as tall as its first three dishes (rows differ in height between phone and
// desktop layouts, so it is measured), and scrolls beyond.
const list = ref<HTMLElement | null>(null)
const maxHeight = ref<string | undefined>(undefined)
function measure() {
  const el = list.value
  if (props.manage || !el) return void (maxHeight.value = undefined)
  const rows = el.querySelectorAll<HTMLElement>('.dishrow')
  if (rows.length <= 3) return void (maxHeight.value = undefined)
  const third = rows[2]!
  // Plus a peek of the fourth row: on phones the scrollbar only shows while scrolling, so the cut
  // row is what tells that there is more.
  maxHeight.value = `${third.offsetTop + third.offsetHeight - el.offsetTop + 28}px`
}
// Re-measured when the list or any row changes size (width, web font loaded, a longer name).
let ro: ResizeObserver | null = null
function observe() {
  if (!ro || !list.value) return
  ro.disconnect()
  ro.observe(list.value)
  list.value.querySelectorAll('.dishrow').forEach((r) => ro!.observe(r))
}
onMounted(() => {
  measure()
  ro = new ResizeObserver(() => measure())
  observe()
  document.fonts?.ready.then(measure)
})
onBeforeUnmount(() => ro?.disconnect())
watch(
  () => [props.dishes, props.manage],
  () =>
    nextTick(() => {
      measure()
      observe()
      onScroll()
    }),
)

// The fade at the bottom says there is more; it goes once scrolled to the end.
const more = ref(false)
function onScroll() {
  const el = list.value
  more.value = !!el && !!maxHeight.value && el.scrollTop + el.clientHeight < el.scrollHeight - 1
}
watch(maxHeight, () => nextTick(onScroll))
</script>

<template>
  <UCard class="dishes">
    <template #header>
      <div class="flex items-center justify-between">
        <h2 class="font-bold text-highlighted">{{ manage ? 'Plats' : 'Mes plats' }}</h2>
        <UButton v-if="manage" variant="ghost" size="sm" icon="i-iconoir-plus" @click="emit('open', null)">Nouveau</UButton>
        <UButton v-else variant="ghost" size="sm" trailing-icon="i-iconoir-nav-arrow-right" @click="emit('manage')">Gérer</UButton>
      </div>
    </template>
    <p v-if="!dishes.length" class="text-sm text-muted">Aucun plat. Crée un meal prep (ex. une soupe en 6 portions) ou un plat que tu refais souvent.</p>
    <div
      ref="list"
      class="dishlist"
      :class="{ scroll: !!maxHeight, more }"
      :style="maxHeight ? { maxHeight } : undefined"
      :tabindex="maxHeight ? 0 : undefined"
      :role="maxHeight ? 'region' : undefined"
      :aria-label="maxHeight ? 'Mes plats, liste qui défile' : undefined"
      @scroll.passive="onScroll"
    >
      <div v-for="d in dishes" :key="d.id" class="dishrow" :class="{ out: !d.available }">
        <button type="button" class="info" @click="emit('open', d)">
          <b class="text-highlighted">{{ d.name }}</b>
          <span class="text-sm text-muted num">{{ fmt(d.kcal) }} kcal · P {{ fmt1(d.protein) }} · G {{ fmt1(d.carbs) }} · L {{ fmt1(d.fat) }} / portion</span>
          <span v-if="manage && d.deletes_at" class="text-sm text-muted" data-testid="deleted-in">{{ deletedIn(d.deletes_at) }}</span>
        </button>
        <div class="flex items-center justify-between gap-2">
          <template v-if="d.kind === 'batch'">
            <UFieldGroup v-if="manage" size="sm">
              <UButton color="neutral" variant="soft" icon="i-iconoir-minus" :disabled="busy === d.id" :aria-label="`Une portion de moins pour ${d.name}`" @click="adjust(d, -1)" />
              <UButton color="neutral" variant="soft" class="num min-w-14 justify-center" tabindex="-1">{{ stock(d) }}</UButton>
              <UButton color="neutral" variant="soft" icon="i-iconoir-plus" :disabled="busy === d.id" :aria-label="`Une portion de plus pour ${d.name}`" @click="adjust(d, 1)" />
            </UFieldGroup>
            <UBadge v-else color="neutral" variant="soft" class="num" :aria-label="`${stock(d)} portions restantes`">{{ stock(d) }}</UBadge>
          </template>
          <UBadge v-else color="neutral" variant="soft">récurrent</UBadge>
          <UButton size="sm" :disabled="!d.available || busy === d.id" @click="emit('eat', d)">Manger</UButton>
        </div>
      </div>
    </div>
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
  </UCard>
</template>
