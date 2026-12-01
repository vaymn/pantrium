<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useColorMode } from '@vueuse/core'
import { api, type ApiToken, type User } from '../api'

defineProps<{ user: User }>()
const emit = defineEmits<{ close: []; logout: []; goals: []; questionnaire: [] }>()

// Same store as Nuxt UI's colour-mode integration ('auto' follows the device).
const { store: theme } = useColorMode()
const themes = [['auto', 'Auto', 'i-iconoir-computer'], ['light', 'Clair', 'i-iconoir-sun-light'], ['dark', 'Sombre', 'i-iconoir-half-moon']] as const

const tokens = ref<ApiToken[]>([])
const name = ref('Claude')
const created = ref<string | null>(null)
const error = ref('')
const confirmId = ref<string | null>(null)
const mcpUrl = `${location.origin}/mcp`
const version = ref('')

const fmtDate = (s: string | null) => (s ? new Date(s).toLocaleString('fr-FR', { dateStyle: 'short', timeStyle: 'short' }) : 'jamais')

async function refresh() {
  try {
    tokens.value = await api.tokens()
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec.'
  }
}
onMounted(() => {
  refresh()
  api.health().then((h) => (version.value = h.version)).catch(() => {})
})

async function create() {
  error.value = ''
  try {
    created.value = (await api.createToken(name.value)).secret
    await refresh()
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec.'
  }
}

async function revoke(t: ApiToken) {
  if (confirmId.value !== t.id) {
    confirmId.value = t.id
    setTimeout(() => (confirmId.value = null), 3000)
    return
  }
  await api.revokeToken(t.id).catch(() => {})
  confirmId.value = null
  refresh()
}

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
  <USlideover :open="true" :title="`Compte : ${user.email}`" @update:open="(v: boolean) => !v && emit('close')">
    <template #body>
      <div class="flex flex-col gap-6">
        <UButton block variant="soft" icon="i-iconoir-triangle-flag" @click="emit('goals')">Objectifs journaliers</UButton>
        <UButton block variant="ghost" icon="i-iconoir-list" @click="emit('questionnaire')">Refaire le questionnaire</UButton>

        <section class="flex flex-col gap-2">
          <h3 class="font-bold text-highlighted">Thème</h3>
          <UFieldGroup role="group" aria-label="Thème">
            <UButton v-for="[t, label, icon] in themes" :key="t" :icon="icon" :variant="theme === t ? 'solid' : 'soft'" color="neutral" :aria-pressed="theme === t" @click="theme = t">{{ label }}</UButton>
          </UFieldGroup>
          <p class="text-sm text-muted">« Auto » suit le réglage clair ou sombre de l'appareil. Le choix est mémorisé sur cet appareil.</p>
        </section>

        <section class="flex flex-col gap-3">
          <h3 class="font-bold text-highlighted">Accès MCP</h3>
          <p class="text-sm text-muted">URL du serveur MCP : <code class="break-all">{{ mcpUrl }}</code>, avec l'en-tête <code>Authorization: Bearer &lt;token&gt;</code>.</p>
          <div v-for="t in tokens" :key="t.id" class="flex items-center justify-between gap-3">
            <div class="min-w-0">
              <div class="font-bold text-highlighted">{{ t.name }}</div>
              <div class="text-xs text-muted num">créé le {{ fmtDate(t.created_at) }} · dernier usage : {{ fmtDate(t.last_used_at) }}</div>
            </div>
            <UButton size="sm" color="error" variant="soft" @click="revoke(t)">{{ confirmId === t.id ? 'Confirmer' : 'Révoquer' }}</UButton>
          </div>
          <form class="flex gap-2" @submit.prevent="create">
            <UInput v-model="name" maxlength="80" aria-label="Nom du token" class="flex-1" />
            <UButton type="submit" variant="soft" :disabled="!name.trim()">Créer un token</UButton>
          </form>
          <UAlert v-if="created" color="primary" variant="subtle" title="Copie ce token maintenant, il ne sera plus affiché" :description="created" :ui="{ description: 'break-all font-mono' }" />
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
