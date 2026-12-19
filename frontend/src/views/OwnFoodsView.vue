<script setup lang="ts">
// "Mes aliments": the foods the reference table (Ciqual) lacks, to use in recipes. Recipes copy
// their values: changing or deleting one here never changes a recipe.
import { ref } from 'vue'
import { useLatestLoad } from '../composables/load'
import { api, type OwnFood } from '../api'
import { fmt, fmt1, perLabel } from '../format'
import OwnFoodSheet from '../sheets/OwnFoodSheet.vue'

const foods = ref<OwnFood[]>([])
// undefined = closed, null = new
const open = ref<OwnFood | null | undefined>(undefined)
const { error, reload } = useLatestLoad(
  () => api.ownFoods(),
  (f) => (foods.value = f),
)
</script>

<template>
  <section class="flex flex-col gap-4">
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    <div class="flex items-center justify-between gap-3">
      <h2 class="text-lg font-bold text-highlighted">Mes aliments</h2>
      <UButton variant="ghost" size="sm" icon="i-iconoir-plus" @click="open = null">Nouveau</UButton>
    </div>
    <p class="text-sm text-muted">
      Les aliments absents de la table de référence (produits de marque, préparations maison…). Une recette copie leurs valeurs : les modifier ici ne change pas les recettes.
    </p>
    <UEmpty v-if="!foods.length" variant="soft" icon="i-iconoir-leaf" description="Aucun aliment. Les aliments courants viennent de la table de référence, directement depuis une recette." />
    <UCard v-else>
      <button v-for="i in foods" :key="i.id" type="button" class="ingrow" @click="open = i">
        <b class="text-highlighted">{{ i.name }}</b>
        <span class="text-sm text-muted num">{{ fmt(i.kcal) }} kcal · P {{ fmt1(i.protein) }} · G {{ fmt1(i.carbs) }} · L {{ fmt1(i.fat) }} / {{ perLabel(i.unit) }}</span>
      </button>
    </UCard>
    <OwnFoodSheet v-if="open !== undefined" :key="open?.id ?? 'new'" :food="open" @close="open = undefined" @saved="open = undefined; reload()" />
  </section>
</template>
