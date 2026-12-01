<script setup lang="ts">
// Account pages (#139): /compte/profil and /compte/parametres, opened from the menu.
import { computed } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import type { TabsItem } from '@nuxt/ui'
import ProfilePanel from '../components/account/ProfilePanel.vue'
import SettingsPanel from '../components/account/SettingsPanel.vue'

const route = useRoute()
const router = useRouter()
const sub = computed({
  get: () => (route.name === 'account-settings' ? 'settings' : 'profile'),
  set: (v: string) => void router.push(v === 'settings' ? '/compte/parametres' : '/compte/profil'),
})
const subs: TabsItem[] = [
  { label: 'Profil', value: 'profile', icon: 'i-iconoir-user' },
  { label: 'Paramètres', value: 'settings', icon: 'i-iconoir-settings' },
]
</script>

<template>
  <section class="mx-auto flex w-full max-w-2xl flex-col gap-4">
    <UTabs v-model="sub" :items="subs" :content="false" variant="pill" size="md" role="group" aria-label="Profil ou paramètres" class="self-start" :ui="{ indicator: 'hidden', trigger: 'grow-0 px-4 rounded-full data-[state=active]:bg-primary data-[state=active]:text-inverted' }" />
    <ProfilePanel v-if="sub === 'profile'" />
    <SettingsPanel v-else />
  </section>
</template>
