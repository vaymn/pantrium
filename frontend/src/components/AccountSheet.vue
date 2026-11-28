<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { api, type ApiToken, type User } from '../api'
import { applyTheme, storedTheme, type Theme } from '../theme'

defineProps<{ user: User }>()
const emit = defineEmits<{ close: []; logout: []; goals: [] }>()

const tokens = ref<ApiToken[]>([])
const name = ref('Claude')
const created = ref<string | null>(null)
const error = ref('')
const confirmId = ref<string | null>(null)
const mcpUrl = `${location.origin}/mcp`
const theme = ref<Theme>(storedTheme())
const themes: [Theme, string][] = [['auto', 'Auto'], ['light', 'Clair'], ['dark', 'Sombre']]
function setTheme(t: Theme) {
  theme.value = t
  applyTheme(t)
}

const fmtDate = (s: string | null) => (s ? new Date(s).toLocaleString('fr-FR', { dateStyle: 'short', timeStyle: 'short' }) : 'jamais')

async function refresh() {
  try {
    tokens.value = await api.tokens()
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec.'
  }
}
onMounted(refresh)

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
  <div class="scrim" @click.self="emit('close')">
    <div class="sheet">
      <div class="sheet-head">
        <h2>Compte : {{ user.name }}</h2>
        <button type="button" class="iconbtn" aria-label="Fermer" @click="emit('close')">×</button>
      </div>

      <button type="button" class="btn" @click="emit('goals')">Objectifs journaliers</button>

      <h2>Thème</h2>
      <div class="segmented" role="group" aria-label="Thème">
        <button v-for="[t, label] in themes" :key="t" type="button" :aria-pressed="theme === t" @click="setTheme(t)">{{ label }}</button>
      </div>
      <p class="hint">« Auto » suit le réglage clair ou sombre de l'appareil. Le choix est mémorisé sur cet appareil.</p>

      <h2>Accès MCP</h2>
      <p class="hint">URL du serveur MCP : <code>{{ mcpUrl }}</code>, avec l'en-tête <code>Authorization: Bearer &lt;token&gt;</code>.</p>
      <div v-for="t in tokens" :key="t.id" class="dishrow">
        <div class="info"><b>{{ t.name }}</b><span class="num">créé le {{ fmtDate(t.created_at) }} · dernier usage : {{ fmtDate(t.last_used_at) }}</span></div>
        <button type="button" class="btn small danger" @click="revoke(t)">{{ confirmId === t.id ? 'Confirmer' : 'Révoquer' }}</button>
      </div>
      <div class="actions">
        <input v-model="name" maxlength="80" aria-label="Nom du token" />
        <button type="button" class="btn" :disabled="!name.trim()" @click="create">Créer un token</button>
      </div>
      <div v-if="created" class="secret">
        <p class="hint">Copie ce token maintenant, il ne sera plus affiché :</p>
        <code class="num">{{ created }}</code>
      </div>
      <p v-if="error" class="hint err">{{ error }}</p>

      <button type="button" class="btn danger" @click="logout">Se déconnecter</button>
    </div>
  </div>
</template>
