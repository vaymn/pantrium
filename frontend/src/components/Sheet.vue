<script setup lang="ts">
// A form window: Nuxt UI modal, closed by its parent (mounted with v-if). The default slot is the
// body; `actions` goes in the footer. Wrap the content in <form> so Enter submits.
defineProps<{ title: string; description?: string }>()
const emit = defineEmits<{ close: []; submit: [] }>()
</script>

<template>
  <UModal :open="true" :title="title" :description="description" :ui="{ content: 'sm:max-w-xl' }" @update:open="(v: boolean) => !v && emit('close')">
    <template #body>
      <form id="sheet-form" class="flex flex-col gap-4" novalidate @submit.prevent="emit('submit')">
        <slot />
      </form>
    </template>
    <template v-if="$slots.actions" #footer>
      <div class="flex w-full flex-wrap justify-end gap-2">
        <slot name="actions" />
      </div>
    </template>
  </UModal>
</template>
