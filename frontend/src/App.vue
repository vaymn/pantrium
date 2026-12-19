<script setup lang="ts">
// The shell: session, tabs and the account / goals sheets. Each view loads its own data and
// reloads when `revision` changes (composables/revision.ts).
import { computed, defineAsyncComponent, onMounted, watch, watchEffect } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { fr } from '@nuxt/ui/locale'
import type { TabsItem } from '@nuxt/ui'
import { api } from './api'
import { changed } from './composables/revision'
import { checkSession, loggedIn, signedOut, user } from './composables/session'
import { useSheet } from './composables/sheets'
import { openTab, view, type View } from './composables/tabs'
import { useTodayTicker } from './composables/today'
import { longDate } from './format'
import AccountSheet from './sheets/AccountSheet.vue'
import GoalsSheet from './sheets/GoalsSheet.vue'
import DayView from './views/DayView.vue'
import DishesView from './views/DishesView.vue'
import LoginView from './views/LoginView.vue'
import SignupView from './views/SignupView.vue'
// Secondary views load on demand (they pull in UTable and the recipe editors).
const HistoryView = defineAsyncComponent(() => import('./views/HistoryView.vue'))
const RecipesView = defineAsyncComponent(() => import('./views/RecipesView.vue'))
const CalendarView = defineAsyncComponent(() => import('./views/CalendarView.vue'))
const OnboardingView = defineAsyncComponent(() => import('./views/OnboardingView.vue'))
const AccountView = defineAsyncComponent(() => import('./views/AccountView.vue'))
const AdminView = defineAsyncComponent(() => import('./views/AdminView.vue'))
const OwnFoodsView = defineAsyncComponent(() => import('./views/OwnFoodsView.vue'))
const PasswordCard = defineAsyncComponent(() => import('./components/account/PasswordCard.vue'))

const route = useRoute()
const router = useRouter()
useTodayTicker()
onMounted(checkSession)

// The signup page is for logged-out visitors only.
watch([user, () => route.name], ([u, name]) => {
  if (u && name === 'signup') router.replace('/jour')
  // Administration is for admins (the server refuses anyone else anyway).
  if (u && name === 'admin' && !u.is_admin) router.replace('/jour')
})

const tab = computed({ get: () => view.value, set: (v: View) => void openTab(v) })
const tabs: TabsItem[] = [
  { label: 'Jour', value: 'day', icon: 'i-iconoir-sun-light' },
  { label: 'Calendrier', value: 'calendar', icon: 'i-iconoir-calendar' },
  { label: 'Historique', value: 'history', icon: 'i-iconoir-graph-up' },
  { label: 'Recettes', value: 'recipes', icon: 'i-iconoir-book' },
  { label: 'Plats', value: 'dishes', icon: 'i-iconoir-cutlery' },
]

// Bookmark names. The recipes view names its open recipe itself.
const TITLES: Record<View, string> = { day: 'Jour', calendar: 'Calendrier', history: 'Historique', recipes: 'Recettes', dishes: 'Plats', 'own-foods': 'Mes aliments', onboarding: 'Questionnaire', account: 'Compte', admin: 'Administration' }
watchEffect(() => {
  if (route.name === 'recipe') return
  const what =
    route.name === 'day' && route.params.date
      ? longDate(String(route.params.date))
      : route.name === 'account-profile'
        ? 'Profil'
        : route.name === 'account-settings'
          ? 'Paramètres'
          : TITLES[view.value]
  document.title = user.value ? `${what} · Pantrium` : 'Pantrium'
})

const accountOpen = useSheet(false)
const goalsOpen = useSheet(false)
function questionnaire() {
  goalsOpen.value = false
  router.push('/objectifs/questionnaire')
}
// From the menu: close it first (an open sheet blocks navigation), then go.
function openPage(path: string) {
  accountOpen.value = false
  router.push(path)
}
</script>

<template>
  <UApp :toaster="{ position: 'bottom-center' }" :locale="fr">
    <main v-if="user === null" class="page">
      <SignupView v-if="route.name === 'signup'" @logged="loggedIn" />
      <LoginView v-else @logged="loggedIn" />
    </main>
    <!-- After an admin reset: nothing but choosing a new password (the server refuses the rest). -->
    <main v-else-if="user?.must_change_password" class="page">
      <section class="mx-auto flex w-full max-w-md flex-col gap-4 pt-8">
        <PasswordCard forced />
        <UButton variant="ghost" color="neutral" icon="i-iconoir-log-out" class="self-center" @click="api.logout().finally(() => signedOut(true))">Se déconnecter</UButton>
      </section>
    </main>
    <main v-else-if="user" class="page">
      <header class="flex items-center justify-between gap-3">
        <!-- The active tab carries its own pill: the library's indicator is positioned from a JS
             measure of the labels, which went wrong while the web font loaded or after a reload.
             Phones: five tabs do not fit with their labels, so inactive tabs show their icon only
             (the label stays for screen readers). -->
        <UTabs v-model="tab" :items="tabs" :content="false" size="md" variant="pill" role="group" aria-label="Vue" :ui="{
            indicator: 'hidden',
            trigger: 'grow-0 px-3 rounded-full data-[state=active]:bg-primary data-[state=active]:text-inverted',
            label: 'max-sm:group-data-[state=inactive]:sr-only',
          }"
        />
        <div class="flex items-center gap-2">
          <UButton class="hidden sm:inline-flex" variant="ghost" icon="i-iconoir-triangle-flag" @click="goalsOpen = true">Objectifs</UButton>
          <UButton variant="soft" color="neutral" icon="i-iconoir-menu" aria-label="Menu du compte" @click="accountOpen = true" />
        </div>
      </header>

      <OnboardingView v-if="view === 'onboarding'" />
      <AccountView v-else-if="view === 'account'" />
      <AdminView v-else-if="view === 'admin' && user.is_admin" />
      <OwnFoodsView v-else-if="view === 'own-foods'" />
      <HistoryView v-else-if="view === 'history'" />
      <RecipesView v-else-if="view === 'recipes'" />
      <CalendarView v-else-if="view === 'calendar'" />
      <DishesView v-else-if="view === 'dishes'" />
      <DayView v-else />

      <GoalsSheet v-if="goalsOpen" @close="goalsOpen = false" @saved="goalsOpen = false; changed()" @questionnaire="questionnaire" />
      <AccountSheet v-if="accountOpen" :user="user" @close="accountOpen = false" @logout="signedOut(true)" @open="openPage" />
    </main>
  </UApp>
</template>
