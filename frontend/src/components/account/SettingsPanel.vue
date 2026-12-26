<script setup lang="ts">
// Settings (#141): how to connect an agent through MCP, with ready-to-copy configurations, and
// the API tokens (create, rename, revoke). First, the automatic deletion of the dishes out of stock (#204).
import { computed, onMounted, ref, watch } from 'vue'
import { useToast } from '@nuxt/ui/composables/useToast'
import { api, errorMessage, type ApiToken } from '../../api'
import { useLatestLoad } from '../../composables/load'
import { changed, revision } from '../../composables/revision'
import { copyText } from '../../copy'

const toast = useToast()
const tokens = ref<ApiToken[]>([])
const name = ref('Claude')
// The secret of the token just created: shown once, and put into the examples.
const created = ref<string | null>(null)
const createdId = ref<string | null>(null)
const error = ref('')
const confirmId = ref<string | null>(null)
const renaming = ref<{ id: string; name: string } | null>(null)
const mcpUrl = `${location.origin}/mcp`
const fmtDate = (s: string | null) => (s ? new Date(s).toLocaleString('fr-FR', { dateStyle: 'short', timeStyle: 'short' }) : 'jamais')

const token = computed(() => created.value ?? '<token>')
const claudeCode = computed(() => `claude mcp add --transport http pantrium ${mcpUrl} \\\n  --header "Authorization: Bearer ${token.value}"`)
const jsonConfig = computed(() =>
  JSON.stringify({ mcpServers: { pantrium: { type: 'http', url: mcpUrl, headers: { Authorization: `Bearer ${token.value}` } } } }, null, 2),
)

async function copy(text: string, what: string) {
  if (await copyText(text)) toast.add({ title: `${what} copié`, icon: 'i-iconoir-check-circle', color: 'success' })
  else toast.add({ title: 'Copie impossible : sélectionne le texte à la main', icon: 'i-iconoir-warning-circle', color: 'error' })
}

async function refresh() {
  try {
    tokens.value = await api.tokens()
    error.value = ''
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec.'
  }
}
// Off by default, saved as soon as switched. null = not loaded yet.
const cleanup = ref<boolean | null>(null)
const switching = ref(false)
const switchError = ref('')
const { error: cleanupError } = useLatestLoad(api.dishCleanup, (c) => {
  // An answer asked for before the click must not flip the switch back; `changed()` loads again.
  if (!switching.value) cleanup.value = c.enabled
})
async function setCleanup(on: boolean) {
  switching.value = true
  switchError.value = ''
  try {
    cleanup.value = (await api.setDishCleanup(on)).enabled
    changed()
  } catch (e) {
    switchError.value = errorMessage(e, "Échec de l'enregistrement.")
  } finally {
    switching.value = false
  }
}

onMounted(refresh)
watch(revision, refresh)

async function create() {
  error.value = ''
  try {
    const t = await api.createToken(name.value)
    created.value = t.secret
    createdId.value = t.id
    await refresh()
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec.'
  }
}

async function rename() {
  const r = renaming.value
  if (!r) return
  error.value = ''
  try {
    await api.renameToken(r.id, r.name)
    renaming.value = null
    await refresh()
  } catch (e) {
    error.value = e instanceof Error ? `Renommage impossible : ${e.message}` : 'Renommage impossible.'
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
    // The secret shown (and put into the examples) no longer works.
    if (createdId.value === t.id) created.value = createdId.value = null
  } catch (e) {
    error.value = e instanceof Error ? `Révocation impossible : ${e.message}` : 'Révocation impossible.'
  }
  refresh()
}
</script>

<template>
  <div class="flex flex-col gap-4">
    <UCard>
      <template #header><h2 class="font-bold text-highlighted">Plats</h2></template>
      <div class="flex flex-col gap-3">
        <USwitch
          :model-value="cleanup ?? false"
          :loading="switching"
          :disabled="cleanup === null"
          label="Supprimer automatiquement les plats épuisés"
          description="Un plat préparé resté à 0 portion pendant 48 h est supprimé. Remettre une portion annule la suppression. Les repas déjà notés sont conservés."
          @update:model-value="setCleanup"
        />
        <UAlert v-if="switchError || cleanupError" color="error" variant="soft" :title="switchError || cleanupError" icon="i-iconoir-warning-circle" />
      </div>
    </UCard>

    <UCard>
      <template #header><h2 class="font-bold text-highlighted">Connexion MCP</h2></template>
      <div class="flex flex-col gap-4">
        <p class="text-sm text-muted">
          Un agent (Claude Code…) enregistre tes repas et activités par le serveur MCP, joignable sur le réseau local uniquement.
          Il s'authentifie avec un token, envoyé dans l'en-tête <code>Authorization: Bearer &lt;token&gt;</code>.
        </p>
        <div class="flex items-center gap-2">
          <code data-testid="mcp-url" class="min-w-0 flex-1 break-all rounded-lg bg-elevated px-3 py-2 text-sm">{{ mcpUrl }}</code>
          <UButton size="sm" variant="soft" icon="i-iconoir-copy" aria-label="Copier l'URL" @click="copy(mcpUrl, 'URL')" />
        </div>
        <div class="flex flex-col gap-2">
          <div class="flex items-center justify-between gap-2">
            <h3 class="text-sm font-bold text-highlighted">Claude Code</h3>
            <UButton size="sm" variant="ghost" icon="i-iconoir-copy" @click="copy(claudeCode, 'Commande')">Copier</UButton>
          </div>
          <pre data-testid="config-claude-code" class="overflow-x-auto rounded-lg bg-elevated p-3 text-xs">{{ claudeCode }}</pre>
        </div>
        <div class="flex flex-col gap-2">
          <div class="flex items-center justify-between gap-2">
            <h3 class="text-sm font-bold text-highlighted">Client configuré par fichier JSON</h3>
            <UButton size="sm" variant="ghost" icon="i-iconoir-copy" @click="copy(jsonConfig, 'Configuration')">Copier</UButton>
          </div>
          <pre data-testid="config-json" class="overflow-x-auto rounded-lg bg-elevated p-3 text-xs">{{ jsonConfig }}</pre>
        </div>
        <p v-if="!created" class="text-xs text-muted">Crée un token ci-dessous : il sera inséré dans ces exemples.</p>
      </div>
    </UCard>

    <UCard>
      <template #header><h2 class="font-bold text-highlighted">Tokens</h2></template>
      <div class="flex flex-col gap-3">
        <p v-if="!tokens.length" class="text-sm text-muted">Aucun token.</p>
        <div v-for="t in tokens" :key="t.id" data-testid="token-row" class="flex items-center justify-between gap-3">
          <form v-if="renaming?.id === t.id" class="flex min-w-0 flex-1 gap-2" @submit.prevent="rename">
            <UInput v-model="renaming.name" maxlength="80" aria-label="Nouveau nom du token" class="flex-1" autofocus />
            <UButton type="submit" size="sm" :disabled="!renaming.name.trim()">OK</UButton>
            <UButton size="sm" variant="ghost" color="neutral" @click="renaming = null">Annuler</UButton>
          </form>
          <template v-else>
            <div class="min-w-0">
              <div class="font-bold text-highlighted">{{ t.name }}</div>
              <div class="text-xs text-muted num">créé le {{ fmtDate(t.created_at) }} · dernier usage : {{ fmtDate(t.last_used_at) }}</div>
            </div>
            <div class="flex shrink-0 gap-1">
              <UButton size="sm" variant="ghost" icon="i-iconoir-edit-pencil" :aria-label="`Renommer ${t.name}`" @click="renaming = { id: t.id, name: t.name }" />
              <UButton size="sm" color="error" variant="soft" @click="revoke(t)">{{ confirmId === t.id ? 'Confirmer' : 'Révoquer' }}</UButton>
            </div>
          </template>
        </div>
        <form class="flex gap-2" @submit.prevent="create">
          <UInput v-model="name" maxlength="80" aria-label="Nom du token" class="flex-1" />
          <UButton type="submit" variant="soft" :disabled="!name.trim()">Créer un token</UButton>
        </form>
        <UAlert v-if="created" color="primary" variant="subtle" title="Copie ce token maintenant, il ne sera plus affiché" :description="created" :ui="{ description: 'break-all font-mono' }">
          <template #actions>
            <UButton size="sm" variant="soft" icon="i-iconoir-copy" @click="copy(created!, 'Token')">Copier le token</UButton>
          </template>
        </UAlert>
        <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
      </div>
    </UCard>
  </div>
</template>
