<script setup lang="ts">
import { ref } from 'vue'
import { api, type User } from '../api'

const emit = defineEmits<{ logged: [user: User] }>()
const email = ref('')
const password = ref('')
const error = ref('')
const busy = ref(false)

async function submit() {
  busy.value = true
  error.value = ''
  try {
    emit('logged', await api.login(email.value, password.value))
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Connexion impossible.'
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <UCard class="mx-auto mt-[12vh] w-full max-w-sm">
    <form class="flex flex-col gap-4" @submit.prevent="submit">
      <div class="flex items-center justify-center gap-2">
        <UIcon name="i-iconoir-leaf" class="size-7 text-primary" />
        <h1 class="text-2xl font-extrabold text-highlighted">Pantrium</h1>
      </div>
      <UFormField label="Adresse e-mail"><UInput v-model="email" type="email" inputmode="email" autocomplete="username" autocapitalize="none" spellcheck="false" autofocus class="w-full" /></UFormField>
      <UFormField label="Mot de passe"><UInput v-model="password" type="password" autocomplete="current-password" class="w-full" /></UFormField>
      <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
      <UButton type="submit" block :loading="busy" :disabled="!email.trim() || !password">Se connecter</UButton>
    </form>
  </UCard>
</template>
