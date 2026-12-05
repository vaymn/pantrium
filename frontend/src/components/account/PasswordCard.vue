<script setup lang="ts">
// Password change (#140): the current one, then the new one twice. The server closes the other
// browser sessions; this one and the API tokens stay.
import { computed, ref } from 'vue'
import { useToast } from '@nuxt/ui/composables/useToast'
import { api } from '../../api'
import { user } from '../../composables/session'

// `forced`: after an admin reset, the temporary password must be replaced before anything else.
const props = defineProps<{ forced?: boolean }>()
const MIN = 10
const toast = useToast()
const f = ref({ current: '', next: '', confirm: '' })
const error = ref('')
const busy = ref(false)
const tooShort = computed(() => f.value.next.length > 0 && [...f.value.next].length < MIN)
const mismatch = computed(() => f.value.confirm.length > 0 && f.value.confirm !== f.value.next)
const ready = computed(() => f.value.current && [...f.value.next].length >= MIN && f.value.confirm === f.value.next)

async function save() {
  if (!ready.value) return
  busy.value = true
  error.value = ''
  try {
    await api.changePassword(f.value.current, f.value.next)
    f.value = { current: '', next: '', confirm: '' }
    // The app opens once the temporary password is replaced.
    if (user.value?.must_change_password) user.value = { ...user.value, must_change_password: false }
    toast.add({ title: 'Mot de passe changé', description: 'Tes autres appareils sont déconnectés.', icon: 'i-iconoir-check-circle', color: 'success' })
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec du changement.'
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <UCard>
    <template #header><h2 class="font-bold text-highlighted">{{ props.forced ? 'Choisis un nouveau mot de passe' : 'Mot de passe' }}</h2></template>
    <form class="flex flex-col gap-4" @submit.prevent="save">
      <!-- For password managers: the account this form belongs to. -->
      <input type="text" name="username" autocomplete="username" :value="user?.email" hidden readonly />
      <p v-if="props.forced" class="text-sm text-muted">Ton mot de passe a été réinitialisé par un administrateur. Remplace le mot de passe provisoire qu'il t'a transmis pour accéder à l'application.</p>
      <UFormField :label="props.forced ? 'Mot de passe provisoire' : 'Mot de passe actuel'"><UInput v-model="f.current" type="password" autocomplete="current-password" class="w-full" /></UFormField>
      <UFormField label="Nouveau mot de passe" :error="tooShort ? `Au moins ${MIN} caractères.` : undefined" :help="tooShort ? undefined : `Au moins ${MIN} caractères.`">
        <UInput v-model="f.next" type="password" autocomplete="new-password" class="w-full" />
      </UFormField>
      <UFormField label="Confirmation" :error="mismatch ? 'Les deux mots de passe diffèrent.' : undefined">
        <UInput v-model="f.confirm" type="password" autocomplete="new-password" class="w-full" />
      </UFormField>
      <p v-if="!props.forced" class="text-sm text-muted">Tes autres appareils seront déconnectés. Les tokens MCP continuent de fonctionner.</p>
      <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
      <UButton type="submit" variant="soft" class="self-start" :loading="busy" :disabled="!ready">Changer le mot de passe</UButton>
    </form>
  </UCard>
</template>
