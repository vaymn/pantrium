import { createApp } from 'vue'
import App from './App.vue'
import './style.css'
import './designs.css'

// Design exploration: ?design=a|b|c (remembered), ?design=base to go back to the original look.
const param = new URLSearchParams(location.search).get('design')
try {
  if (param) localStorage.setItem('pantrium-design', param)
} catch {
  /* storage unavailable: the query parameter still applies */
}
let design = param
try {
  design ??= localStorage.getItem('pantrium-design')
} catch {
  /* ignore */
}
if (design && design !== 'base') document.documentElement.dataset.design = design

createApp(App).mount('#app')
