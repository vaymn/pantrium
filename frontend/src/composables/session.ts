import { ref } from 'vue'
import { api, setMustChangePasswordHandler, setUnauthorizedHandler, type User } from '../api'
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
setMustChangePasswordHandler(() => {
  if (user.value && !user.value.must_change_password) {
    closeAllSheets()
    user.value = { ...user.value, must_change_password: true }
  }
})

export function loggedIn(u: User) {
  user.value = u
}
