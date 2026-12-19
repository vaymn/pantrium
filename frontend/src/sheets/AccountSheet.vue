<script setup lang="ts">
// The menu (☰): who is logged in, the account pages, my foods, the theme and logging out (#139).
import { onMounted, ref } from 'vue'
import { useColorMode } from '@vueuse/core'
import { api, displayName, type User } from '../api'

defineProps<{ user: User }>()
const emit = defineEmits<{ close: []; logout: []; open: [path: string] }>()
// Same store as Nuxt UI's colour-mode integration ('auto' follows the device).
const { store: theme } = useColorMode()
const themes = [['auto', 'Auto', 'i-iconoir-computer'], ['light', 'Clair', 'i-iconoir-sun-light'], ['dark', 'Sombre', 'i-iconoir-half-moon']] as const
const error = ref('')
const version = ref('')
onMounted(() => api.health().then((h) => (version.value = h.version)).catch(() => {}))

async function logout() {
  error.value = ''
  try {
    await api.logout()
    emit('logout')
  } catch (e) {
    // Do not pretend to be logged out while the session is still valid on the server.
    error.value = e instanceof Error ? `Déconnexion impossible : ${e.message}` : 'Déconnexion impossible.'
  }
}
</script>

<template>
  <USlideover :open="true" :title="displayName(user)" :description="displayName(user) === user.email ? 'Compte' : user.email" @update:open="(v: boolean) => !v && emit('close')">
    <template #body>
      <div class="flex flex-col gap-6">
        <nav class="flex flex-col gap-2" aria-label="Compte">
          <UButton block variant="soft" icon="i-iconoir-user" class="justify-start" @click="emit('open', '/compte/profil')">Profil</UButton>
          <UButton block variant="soft" icon="i-iconoir-settings" class="justify-start" @click="emit('open', '/compte/parametres')">Paramètres</UButton>
          <UButton block variant="soft" icon="i-iconoir-leaf" class="justify-start" @click="emit('open', '/aliments')">Mes aliments</UButton>
          <UButton v-if="user.is_admin" block variant="soft" icon="i-iconoir-shield-check" class="justify-start" @click="emit('open', '/admin')">Administration</UButton>
        </nav>
        <section class="flex flex-col gap-2">
          <h3 class="font-bold text-highlighted">Thème</h3>
          <UFieldGroup role="group" aria-label="Thème">
            <UButton v-for="[t, label, icon] in themes" :key="t" :icon="icon" :variant="theme === t ? 'solid' : 'soft'" color="neutral" :aria-pressed="theme === t" @click="theme = t">{{ label }}</UButton>
          </UFieldGroup>
          <p class="text-sm text-muted">« Auto » suit le réglage clair ou sombre de l'appareil. Le choix est mémorisé sur cet appareil.</p>
        </section>
        <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
        <p v-if="version" class="text-center text-xs text-muted num" data-testid="version">Pantrium {{ version }}</p>
      </div>
    </template>
    <template #footer>
      <UButton block color="error" variant="soft" icon="i-iconoir-log-out" @click="logout">Se déconnecter</UButton>
    </template>
  </USlideover>
</template>
