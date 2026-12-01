import { ref } from 'vue'
import { api, setUnauthorizedHandler, type User } from '../api'
import { router } from '../router'
import { closeAllSheets } from './sheets'
import { resetTabs } from './tabs'

/** undefined = checking the session, null = logged out. */
export const user = ref<User | null | undefined>(undefined)

export async function checkSession() {
  try {
    user.value = await api.me()
  } catch {
    user.value = null
  }
}

/** Logged out (or session expired): the views unmount, dropping what they showed. An expired
 * session keeps the URL (logging in comes back to it); logging out starts over. */
export function signedOut(explicit = false) {
  user.value = null
  closeAllSheets()
  // Last, once every form is closed (the navigation guard lets it through then).
  if (explicit) {
    resetTabs()
    router.replace('/jour')
  }
}
setUnauthorizedHandler(() => signedOut())

export function loggedIn(u: User) {
  user.value = u
}
