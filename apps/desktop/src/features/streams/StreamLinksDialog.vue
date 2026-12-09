<template>
  <AppDialog :title="`Stream links for ${channel.login}`" @close="emit('close')">
    <ul v-if="channel.streamLinks?.length" aria-label="Saved stream links">
      <li v-for="link in channel.streamLinks" :key="link.url">
        <span>{{ link.url }}</span>
        <UiIconButton
          icon="remove"
          compact
          variant="quiet"
          :label="`Remove ${link.url}`"
          :disabled="pending"
          @click="save(link.url, true)"
        />
      </li>
    </ul>
    <form @submit.prevent="save(url, false)">
      <label
        >Player URL<input
          v-model="url"
          class="form-field"
          type="url"
          required
          placeholder="https://"
      /></label>
      <p v-if="error" role="alert">{{ error }}</p>
      <UiButton variant="primary" type="submit" :disabled="pending">Save link</UiButton>
    </form>
  </AppDialog>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { ref } from 'vue'
import AppDialog from '../../ui/AppDialog.vue'
import UiButton from '../../ui/UiButton.vue'
import UiIconButton from '../../ui/UiIconButton.vue'
import type { JoinedChannel } from '../home/useJoinedChannels'

const props = defineProps<{ channel: JoinedChannel }>()
const emit = defineEmits<{ close: []; saved: [] }>()
const url = ref('')
const pending = ref(false)
const error = ref('')

async function save(address: string, remove: boolean) {
  if (pending.value) return

  pending.value = true
  error.value = ''
  try {
    await invoke('edit_stream_link', {
      membershipId: props.channel.membershipId,
      url: address,
      remove,
    })
    if (!remove) url.value = ''
    emit('saved')
  } catch (reason) {
    error.value = typeof reason === 'string' ? reason : "Couldn't save the stream link."
  } finally {
    pending.value = false
  }
}
</script>

<style scoped>
form,
label {
  display: grid;
  gap: var(--space-1);
}
form {
  gap: var(--space-3);
}
form button {
  justify-self: start;
}
ul {
  padding: 0;
  margin: 0 0 var(--space-3);
}
li {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  border-bottom: 1px solid var(--color-divider);
}
li span {
  overflow-wrap: anywhere;
}
p {
  margin: 0;
  color: var(--color-error);
}
</style>
