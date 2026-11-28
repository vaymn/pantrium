<script setup lang="ts">
// A form window: Nuxt UI modal, closed by its parent (mounted with v-if). The default slot is the
// body; `actions` goes in the footer and receives `form` (the form's id) for submit buttons.
import { useId } from 'vue'

defineProps<{ title: string; description?: string }>()
// Unique per window: two sheets can be open at once (recipe editor + new ingredient), and the
// footer buttons reach their form through `form="<id>"`, which resolves document-wide.
const formId = useId()
const emit = defineEmits<{ close: []; submit: [] }>()
</script>

<template>
  <UModal :open="true" :title="title" :description="description" :ui="{ content: 'sm:max-w-xl' }" @update:open="(v: boolean) => !v && emit('close')">
    <template #body>
      <form :id="formId" class="flex flex-col gap-4" novalidate @submit.prevent="emit('submit')">
        <slot />
      </form>
    </template>
    <template v-if="$slots.actions" #footer>
      <div class="flex w-full flex-wrap justify-end gap-2">
        <slot name="actions" :form="formId" />
      </div>
    </template>
  </UModal>
</template>
