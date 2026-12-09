<template>
  <AppDialog title="Notepad" @close="emit('close')">
    <p v-if="error" role="alert">{{ error }}</p>
    <UiButton v-if="!loaded && !busy" @click="load">Retry</UiButton>
    <template v-if="loaded">
      <table v-if="Object.keys(notes).length">
        <thead>
          <tr>
            <th>Command</th>
            <th>Text</th>
            <th aria-label="Remove command"></th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="(text, command) in notes" :key="command">
            <td>
              <UiButton
                variant="text"
                :data-tooltip="`Insert ${command} into draft`"
                @click="emit('insert', text)"
              >
                {{ command }}
              </UiButton>
            </td>
            <td class="note-text">{{ text }}</td>
            <td>
              <UiIconButton
                variant="quiet"
                icon="remove"
                :label="`Remove ${command}`"
                :disabled="busy"
                @click="edit(command)"
              />
            </td>
          </tr>
        </tbody>
      </table>
      <p v-else>No saved commands.</p>
      <form v-if="adding" @submit.prevent="save">
        <label for="note-command">Command</label>
        <div class="command-name form-field">
          <span aria-hidden="true">!</span
          ><input
            id="note-command"
            ref="nameField"
            :value="name"
            @input="updateName"
            :disabled="busy"
            placeholder="command"
            pattern="[A-Za-z0-9_]+"
            required
          />
        </div>
        <span v-if="duplicate">That command already exists.</span>
        <label for="note-text">Text</label>
        <textarea
          id="note-text"
          v-model="text"
          class="form-field"
          rows="3"
          required
          :disabled="busy"
        />
        <div class="actions">
          <UiButton type="submit" variant="primary" :disabled="!canSave">Save</UiButton>
          <UiButton :disabled="busy" @click="adding = false">Cancel</UiButton>
        </div>
      </form>
      <div v-else class="actions">
        <UiButton variant="primary" :disabled="busy" @click="add('')">Add</UiButton>
        <UiButton :disabled="busy || !draft.trim()" @click="add(draft)">Save from chatbox</UiButton>
      </div>
    </template>
    <p v-else-if="busy" role="status">Loading commands…</p>
  </AppDialog>
</template>

<script setup lang="ts">
import { computed, inject, nextTick, ref, useTemplateRef } from 'vue'
import AppDialog from '../../ui/AppDialog.vue'
import UiButton from '../../ui/UiButton.vue'
import UiIconButton from '../../ui/UiIconButton.vue'
import { notepadKey } from './notepad'

defineProps<{ draft: string }>()
const emit = defineEmits<{ close: []; insert: [text: string] }>()
const { notes, loaded, busy, error, load, edit } = inject(notepadKey)!
const adding = ref(false)
const name = ref('')
const text = ref('')
const nameField = useTemplateRef('nameField')
const command = computed(() => '!' + name.value)
const duplicate = computed(() => Object.hasOwn(notes.value, command.value))
const canSave = computed(
  () => !busy.value && /^[A-Za-z0-9_]+$/.test(name.value) && text.value.trim() && !duplicate.value,
)

function updateName(event: Event) {
  const input = event.currentTarget as HTMLInputElement
  name.value = input.value.replace(/^!+/, '')
  input.value = name.value
}

async function add(initialText: string) {
  name.value = ''
  text.value = initialText
  adding.value = true
  await nextTick()
  nameField.value?.focus()
}

async function save() {
  if (canSave.value && (await edit(command.value, text.value))) adding.value = false
}
</script>

<style scoped>
.command-name {
  display: flex;
  align-items: baseline;
  gap: var(--space-1);
}
.command-name span {
  color: var(--color-text-muted);
}
.command-name input {
  flex: 1;
  min-width: 0;
  padding: 0;
  border: 0;
  color: inherit;
  background: transparent;
  outline: none;
}

table {
  width: 100%;
  border-collapse: collapse;
  font-size: var(--text-control);
}
th,
td {
  padding: var(--space-2) var(--space-1);
  border-bottom: 1px solid var(--color-divider);
  text-align: start;
  overflow-wrap: anywhere;
}
th {
  color: var(--color-text-muted);
  font-size: var(--text-caption);
  font-weight: 500;
}
.note-text {
  white-space: pre-wrap;
}
form {
  display: grid;
  gap: var(--space-1);
  margin-top: var(--space-3);
  font-size: var(--text-small);
}
.actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-2);
  margin-top: var(--space-2);
}
</style>
