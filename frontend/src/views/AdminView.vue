<script setup lang="ts">
// Account administration (#144), admins only: accounts (address, dates, state, role) and actions,
// each confirmed in a sheet. No user data is shown or reachable from here.
import { computed, onMounted, ref, watch } from 'vue'
import { useToast } from '@nuxt/ui/composables/useToast'
import { api, type AdminAccount } from '../api'
import { revision } from '../composables/revision'
import { user } from '../composables/session'
import { useSheet } from '../composables/sheets'
import { copyText } from '../copy'
import Sheet from '../sheets/Sheet.vue'

type Action = 'reset' | 'disable' | 'enable' | 'anonymize' | 'delete'
const toast = useToast()
const accounts = ref<AdminAccount[]>([])
const loaded = ref(false)
const error = ref('')
const fmtDate = (s: string | null) => (s ? new Date(s).toLocaleString('fr-FR', { dateStyle: 'short', timeStyle: 'short' }) : 'jamais')
const STATES = { active: ['Actif', 'success'], disabled: ['Désactivé', 'warning'], anonymized: ['Anonymisé', 'neutral'] } as const

async function load() {
  try {
    accounts.value = await api.adminUsers()
    error.value = ''
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Échec du chargement.'
  } finally {
    loaded.value = true
  }
}
onMounted(load)
watch(revision, load)

const TEXTS: Record<Action, { title: string; body: string; button: string; color: 'primary' | 'warning' | 'error' }> = {
  reset: { title: 'Réinitialiser le mot de passe', body: "Un mot de passe provisoire va être généré : transmets-le à la personne, qui devra le changer à sa prochaine connexion. Toutes ses sessions sont fermées et ses tokens API révoqués.", button: 'Réinitialiser', color: 'primary' },
  disable: { title: 'Désactiver le compte', body: 'Plus de connexion possible ; ses sessions et tokens sont refusés tant que le compte est désactivé. Ses données sont conservées, et le compte peut être réactivé.', button: 'Désactiver', color: 'warning' },
  enable: { title: 'Réactiver le compte', body: 'La personne peut de nouveau se connecter ; ses sessions et tokens remarchent.', button: 'Réactiver', color: 'primary' },
  anonymize: { title: 'Anonymiser le compte', body: "Irréversible : l'adresse, le prénom, le nom et les réponses du questionnaire sont effacés, le mot de passe, les sessions et les tokens supprimés. Les données nutritionnelles restent, sans identité.", button: 'Anonymiser', color: 'error' },
  delete: { title: 'Supprimer le compte', body: 'Irréversible : le compte et toutes ses données (repas, plats, recettes, pesées…) sont supprimés.', button: 'Supprimer définitivement', color: 'error' },
}

const pending = ref<{ action: Action; account: AdminAccount } | null>(null)
const confirmOpen = useSheet(false)
const typed = ref('')
const busy = ref(false)
const sheetError = ref('')
// The temporary password, shown once after a reset.
const temporary = ref<{ email: string; password: string } | null>(null)
const canConfirm = computed(() => pending.value?.action !== 'delete' || typed.value.trim().toLowerCase() === pending.value.account.email.toLowerCase())

function ask(action: Action, account: AdminAccount) {
  pending.value = { action, account }
  typed.value = ''
  sheetError.value = ''
  confirmOpen.value = true
}

async function confirm() {
  const p = pending.value
  if (!p || !canConfirm.value) return
  busy.value = true
  sheetError.value = ''
  try {
    const id = p.account.id
    if (p.action === 'reset') temporary.value = { email: p.account.email, password: (await api.adminResetPassword(id)).password }
    else if (p.action === 'disable') await api.adminDisable(id)
    else if (p.action === 'enable') await api.adminEnable(id)
    else if (p.action === 'anonymize') await api.adminAnonymize(id)
    else await api.adminDelete(id, typed.value)
    confirmOpen.value = false
    if (p.action !== 'reset') toast.add({ title: 'Fait', icon: 'i-iconoir-check-circle', color: 'success' })
    await load()
  } catch (e) {
    sheetError.value = e instanceof Error ? e.message : 'Échec.'
  } finally {
    busy.value = false
  }
}

async function copyTemporary() {
  if (temporary.value && (await copyText(temporary.value.password))) toast.add({ title: 'Mot de passe copié', icon: 'i-iconoir-check-circle', color: 'success' })
}
</script>

<template>
  <section class="mx-auto flex w-full max-w-2xl flex-col gap-4">
    <h1 class="text-xl font-bold text-highlighted">Administration</h1>
    <p class="text-sm text-muted">Les comptes et leur état. Les données des utilisateurs ne sont pas accessibles d'ici.</p>
    <UAlert v-if="temporary" color="primary" variant="subtle" :title="`Mot de passe provisoire de ${temporary.email}`" description="Transmets-le maintenant : il ne sera plus affiché." icon="i-iconoir-key" close @update:open="temporary = null">
      <template #actions>
        <code data-testid="temporary-password" class="rounded-lg bg-elevated px-3 py-1 font-mono text-base text-highlighted">{{ temporary.password }}</code>
        <UButton size="sm" variant="soft" icon="i-iconoir-copy" @click="copyTemporary">Copier</UButton>
      </template>
    </UAlert>
    <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
    <UCard v-for="a in accounts" :key="a.id" data-testid="admin-account">
      <div class="flex flex-col gap-3">
        <div class="flex flex-wrap items-center gap-2">
          <span class="min-w-0 break-all font-bold text-highlighted">{{ a.email }}</span>
          <UBadge :color="STATES[a.state][1]" variant="subtle">{{ STATES[a.state][0] }}</UBadge>
          <UBadge v-if="a.role === 'admin'" color="primary" variant="subtle" icon="i-iconoir-shield-check">Admin</UBadge>
          <UBadge v-if="a.id === user?.id" color="neutral" variant="outline">Toi</UBadge>
        </div>
        <p class="text-xs text-muted num">Créé le {{ fmtDate(a.created_at) }} · dernière connexion : {{ fmtDate(a.last_login_at) }}</p>
        <div v-if="a.id !== user?.id && a.state !== 'anonymized'" class="flex flex-wrap gap-2">
          <UButton size="sm" variant="soft" icon="i-iconoir-key" @click="ask('reset', a)">Réinitialiser le mot de passe</UButton>
          <UButton v-if="a.state === 'active'" size="sm" variant="soft" color="warning" icon="i-iconoir-prohibition" @click="ask('disable', a)">Désactiver</UButton>
          <UButton v-else size="sm" variant="soft" icon="i-iconoir-check-circle" @click="ask('enable', a)">Réactiver</UButton>
          <UButton size="sm" variant="soft" color="error" icon="i-iconoir-eye-closed" @click="ask('anonymize', a)">Anonymiser</UButton>
          <UButton size="sm" variant="soft" color="error" icon="i-iconoir-trash" @click="ask('delete', a)">Supprimer</UButton>
        </div>
        <div v-else-if="a.state === 'anonymized'" class="flex flex-wrap gap-2">
          <UButton size="sm" variant="soft" color="error" icon="i-iconoir-trash" @click="ask('delete', a)">Supprimer</UButton>
        </div>
      </div>
    </UCard>
    <p v-if="loaded && !accounts.length && !error" class="text-sm text-muted">Aucun compte.</p>

    <Sheet v-if="confirmOpen && pending" :title="TEXTS[pending.action].title" :description="pending.account.email" @close="confirmOpen = false" @submit="confirm">
      <p class="text-sm">{{ TEXTS[pending.action].body }}</p>
      <UFormField v-if="pending.action === 'delete'" label="Retape l'adresse du compte pour confirmer">
        <UInput v-model="typed" autocomplete="off" class="w-full" :placeholder="pending.account.email" />
      </UFormField>
      <UAlert v-if="sheetError" color="error" variant="soft" :title="sheetError" icon="i-iconoir-warning-circle" />
      <template #actions="{ form }">
        <UButton variant="ghost" color="neutral" @click="confirmOpen = false">Annuler</UButton>
        <UButton type="submit" :form="form" :color="TEXTS[pending.action].color" :loading="busy" :disabled="!canConfirm">{{ TEXTS[pending.action].button }}</UButton>
      </template>
    </Sheet>
  </section>
</template>
