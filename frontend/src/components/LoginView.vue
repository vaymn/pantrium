<script setup lang="ts">
import { ref } from 'vue'
import { api, type User } from '../api'

const emit = defineEmits<{ logged: [user: User] }>()
const name = ref('')
const password = ref('')
const error = ref('')
const busy = ref(false)

async function submit() {
  busy.value = true
  error.value = ''
  try {
    emit('logged', await api.login(name.value, password.value))
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Connexion impossible.'
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <form class="card login" @submit.prevent="submit">
    <h1>Pantrium</h1>
    <div class="field"><label for="lName">Nom</label><input id="lName" v-model="name" autocomplete="username" autofocus /></div>
    <div class="field"><label for="lPass">Mot de passe</label><input id="lPass" v-model="password" type="password" autocomplete="current-password" /></div>
    <p v-if="error" class="hint err">{{ error }}</p>
    <button type="submit" class="btn primary" :disabled="busy || !name || !password">Se connecter</button>
  </form>
</template>
