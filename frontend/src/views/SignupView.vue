<script setup lang="ts">
// Account creation (#143). The server applies the real rules (address, password strength,
// throttling); the checks here only answer sooner.
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { api, type User } from '../api'

const emit = defineEmits<{ logged: [user: User] }>()
const router = useRouter()
const f = ref({ email: '', password: '', confirm: '', first_name: '', last_name: '' })
const error = ref('')
const busy = ref(false)
// Closed by the server (PANTRIUM_SIGNUP=false): say so instead of a form that cannot succeed.
const closed = ref(false)
onMounted(() => api.authConfig().then((c) => (closed.value = !c.signup)).catch(() => {}))

const MIN = 10
const tooShort = computed(() => f.value.password.length > 0 && [...f.value.password].length < MIN)
const mismatch = computed(() => f.value.confirm.length > 0 && f.value.confirm !== f.value.password)
const ready = computed(() => f.value.email.trim() && [...f.value.password].length >= MIN && f.value.confirm === f.value.password)

async function submit() {
  if (!ready.value) return
  busy.value = true
  error.value = ''
  try {
    const { email, password, first_name, last_name } = f.value
    const u = await api.signup({ email: email.trim(), password, first_name: first_name.trim() || undefined, last_name: last_name.trim() || undefined })
    emit('logged', u)
    router.replace('/jour')
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Création du compte impossible.'
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <UCard class="mx-auto mt-[8vh] w-full max-w-sm">
    <div v-if="closed" class="flex flex-col gap-4">
      <h1 class="text-center text-2xl font-extrabold text-highlighted">Créer un compte</h1>
      <UAlert color="neutral" variant="soft" icon="i-iconoir-lock" title="Les inscriptions sont fermées." description="Demande un compte à la personne qui gère cette installation." />
      <UButton to="/jour" block variant="soft">Se connecter</UButton>
    </div>
    <form v-else class="flex flex-col gap-4" @submit.prevent="submit">
      <div class="flex flex-col items-center gap-1">
        <div class="flex items-center gap-2">
          <UIcon name="i-iconoir-leaf" class="size-7 text-primary" />
          <h1 class="text-2xl font-extrabold text-highlighted">Créer un compte</h1>
        </div>
        <p class="text-sm text-muted">Pantrium</p>
      </div>
      <UFormField label="Adresse e-mail" required>
        <UInput v-model="f.email" type="email" inputmode="email" autocomplete="username" autocapitalize="none" spellcheck="false" autofocus class="w-full" />
      </UFormField>
      <div class="grid grid-cols-2 gap-3">
        <UFormField label="Prénom" hint="facultatif"><UInput v-model="f.first_name" autocomplete="given-name" maxlength="80" class="w-full" /></UFormField>
        <UFormField label="Nom" hint="facultatif"><UInput v-model="f.last_name" autocomplete="family-name" maxlength="80" class="w-full" /></UFormField>
      </div>
      <UFormField label="Mot de passe" required :error="tooShort ? `Au moins ${MIN} caractères.` : undefined" :help="tooShort ? undefined : `Au moins ${MIN} caractères. Une phrase de plusieurs mots est plus sûre et facile à retenir.`">
        <UInput v-model="f.password" type="password" autocomplete="new-password" maxlength="128" class="w-full" />
      </UFormField>
      <UFormField label="Confirmation" required :error="mismatch ? 'Les deux mots de passe diffèrent.' : undefined">
        <UInput v-model="f.confirm" type="password" autocomplete="new-password" maxlength="128" class="w-full" />
      </UFormField>
      <UAlert v-if="error" color="error" variant="soft" :title="error" icon="i-iconoir-warning-circle" />
      <UButton type="submit" block :loading="busy" :disabled="!ready">Créer mon compte</UButton>
      <p class="text-center text-sm text-muted">
        Déjà un compte ?
        <ULink to="/jour" class="font-semibold text-primary">Se connecter</ULink>
      </p>
    </form>
  </UCard>
</template>
