import { createApp } from 'vue'
import ui from '@nuxt/ui/vue-plugin'
import App from './App.vue'
import { router } from './router'
import './main.css'
import './app.css'

createApp(App).use(router).use(ui).mount('#app')
