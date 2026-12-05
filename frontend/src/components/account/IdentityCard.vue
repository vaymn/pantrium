<script setup lang="ts">
// First and last name, separate from the login address (#140).
import { ref, watch } from 'vue'
import { useToast } from '@nuxt/ui/composables/useToast'
import { api } from '../../api'
import { user } from '../../composables/session'

const toast = useToast()
const f = ref({ first_name: '', last_name: '' })
// Follows the session user (loaded later, or changed elsewhere).
watch(user, (u) => (f.value = { first_name: u?.first_name ?? '', last_name: u?.last_name ?? '' }), { immediate: true })
const error = ref('')
const busy = ref(false)

async function save() {
  busy.value = true
  error.value = ''
  try {
    // Empty clears (the server trims).
    user.value = await api.updateMe({ first_name: f.value.first_name, last_name: f.value.last_name })
    toast.add({ title: 'Nom enregistré', icon: 'i-iconoir-check-circle', color: 'success' })
  } catch (e) {
    error.value = e instanceof Error ? e.message : "Échec de l'enregistrement."
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <UCard>
    <template #header><h2 class="font-bold text-highlighted">Identité</h2></template>
    <form class="flex flex-col gap-4" @submit.prevent="save">
      <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <UFormField label="Prénom" hint="facultatif"><UInput v-model="f.first_name" autocomplete="given-name" maxlength="80" class="w-full" /></UFormField>
        <UFormField label="Nom" hint="facultatif"><UInput v-model="f.last_name" autocomplete="family-name" maxlength="80" class="w-full" /></UFormField>
      </div>
      <UFormField label="Adresse e-mail" help="Ton identifiant de connexion.">
        <UInput :model-value="user?.email" disabled class="w-full" />
      </UFormField>
      <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
      <UButton type="submit" variant="soft" class="self-start" :loading="busy">Enregistrer</UButton>
    </form>
  </UCard>
</template>
