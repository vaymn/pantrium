<script setup lang="ts">
// Settings: how to connect an agent through MCP, and the API tokens (moved from the menu, #139).
import { onMounted, ref, watch } from 'vue'
import { api, type ApiToken } from '../../api'
import { revision } from '../../composables/revision'

const tokens = ref<ApiToken[]>([])
const name = ref('Claude')
const created = ref<string | null>(null)
const error = ref('')
const confirmId = ref<string | null>(null)
const mcpUrl = `${location.origin}/mcp`
const fmtDate = (s: string | null) => (s ? new Date(s).toLocaleString('fr-FR', { dateStyle: 'short', timeStyle: 'short' }) : 'jamais')

async function refresh() {
  try {
    tokens.value = await api.tokens()
    error.value = ''
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec.'
  }
}
onMounted(refresh)
watch(revision, refresh)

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
    setTimeout(() => {
      if (confirmId.value === t.id) confirmId.value = null
    }, 3000)
    return
  }
  confirmId.value = null
  error.value = ''
  try {
    await api.revokeToken(t.id)
  } catch (e) {
    error.value = e instanceof Error ? `Révocation impossible : ${e.message}` : 'Révocation impossible.'
  }
  refresh()
}
</script>

<template>
  <UCard>
    <template #header><h2 class="font-bold text-highlighted">Accès MCP</h2></template>
    <div class="flex flex-col gap-3">
      <p class="text-sm text-muted">URL du serveur MCP : <code class="break-all">{{ mcpUrl }}</code>, avec l'en-tête <code>Authorization: Bearer &lt;token&gt;</code>.</p>
      <div v-for="t in tokens" :key="t.id" data-testid="token-row" class="flex items-center justify-between gap-3">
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
      <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    </div>
  </UCard>
</template>
