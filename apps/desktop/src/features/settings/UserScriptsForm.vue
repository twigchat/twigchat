<template>
  <p v-if="error" role="alert">{{ error }}</p>
  <template v-if="saved">
    <ul v-if="saved.length" aria-label="Saved user scripts">
      <li v-for="script in saved" :key="script.name">
        <label class="choice-field">
          <input
            type="checkbox"
            :checked="script.enabled"
            :disabled="busy"
            @change="toggle(script, $event)"
          />
          {{ script.name }}
        </label>
        <UiIconButton
          icon="remove"
          variant="quiet"
          :label="`Remove ${script.name}`"
          :disabled="busy"
          @click="edit({ kind: 'remove', name: script.name })"
        />
      </li>
    </ul>
    <p v-else>No saved scripts.</p>
    <form @submit.prevent="add">
      <label>Name <input v-model="name" class="form-field" required :disabled="busy" /></label>
      <label
        >Script
        <textarea
          v-model="source"
          class="form-field"
          rows="1"
          wrap="off"
          spellcheck="false"
          required
          :disabled="busy"
        />
      </label>
      <small
        >Twigchat supports the exact same user scripts as the ones you can use in browser extensions
        such as Tampermonkey. Paste the entire user script in to customize the behavior of your
        stream/browser pane</small
      >
      <UiButton type="submit" variant="primary" :disabled="busy || !name.trim() || !source.trim()"
        >Add script</UiButton
      >
    </form>
  </template>
  <UiButton v-else-if="error" @click="load">Retry</UiButton>
  <p v-else role="status">Loading user scripts…</p>
</template>

<script setup lang="ts">
import { inject, onMounted, ref } from 'vue'
import UiButton from '../../ui/UiButton.vue'
import UiIconButton from '../../ui/UiIconButton.vue'
import { userScriptsKey, type UserScript } from './userScripts'

const { saved, busy, error, load, edit } = inject(userScriptsKey)!
const name = ref('')
const source = ref('')
onMounted(load)

async function add() {
  if (await edit({ kind: 'add', name: name.value.trim(), source: source.value })) {
    name.value = ''
    source.value = ''
  }
}

function toggle(script: UserScript, event: Event) {
  const control = event.target as HTMLInputElement
  control.checked = script.enabled
  void edit({ kind: 'enable', name: script.name, enabled: !script.enabled })
}
</script>

<style scoped>
form {
  display: grid;
  gap: var(--space-3);
  justify-items: start;
}
ul {
  list-style: none;
  margin: 0 0 var(--space-4);
  padding: 0;
}
li {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: var(--space-2);
  border-bottom: 1px solid var(--color-divider);
}
.choice-field {
  min-width: 0;
  overflow-wrap: anywhere;
}
li button {
  flex: none;
}
textarea {
  resize: none;
  overflow: hidden;
}
small {
  color: var(--color-text-muted);
}
</style>
