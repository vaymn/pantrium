// Light/dark theme: 'auto' follows the system; an explicit choice is stored per device.
export type Theme = 'auto' | 'light' | 'dark'
const KEY = 'pantrium-theme'

export function storedTheme(): Theme {
  try {
    const t = localStorage.getItem(KEY)
    return t === 'light' || t === 'dark' ? t : 'auto'
  } catch {
    return 'auto'
  }
}

export function applyTheme(t: Theme) {
  if (t === 'auto') delete document.documentElement.dataset.theme
  else document.documentElement.dataset.theme = t
  try {
    if (t === 'auto') localStorage.removeItem(KEY)
    else localStorage.setItem(KEY, t)
  } catch {
    /* storage unavailable: the choice lasts for this page only */
  }
}
