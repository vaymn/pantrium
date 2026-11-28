<script setup lang="ts">
import { onMounted, ref } from 'vue'

const apiOk = ref<boolean | null>(null)
onMounted(async () => {
  try {
    apiOk.value = (await fetch('/api/health')).ok
  } catch {
    apiOk.value = false
  }
})
</script>

<template>
  <main>
    <h1>Pantrium</h1>
    <p>API : {{ apiOk === null ? '…' : apiOk ? 'OK' : 'injoignable' }}</p>
  </main>
</template>
