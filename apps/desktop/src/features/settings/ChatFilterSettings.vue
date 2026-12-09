<template>
  <div v-if="saved" class="filters">
    <p v-if="!isTerm" class="filter-scope">{{ scopeNote }}</p>
    <label v-if="isTerm" class="choice-field">
      <input type="checkbox" :checked="saved.weebFilter" :disabled="busy" @change="toggleBuiltIn" />
      Built-in weeb filter
    </label>
    <ul v-if="saved[list].length" :aria-label="isTerm ? 'Blocked terms' : 'Hidden users'">
      <li v-for="item in saved[list]" :key="item">
        <span>{{ item }}</span>
        <UiIconButton
          icon="remove"
          variant="quiet"
          compact
          :label="`Remove ${item}`"
          :disabled="busy"
          @click="remove(item)"
        />
      </li>
    </ul>
    <p v-else>{{ isTerm ? 'No custom terms.' : 'No hidden users.' }}</p>
    <p v-if="isTerm" class="filter-scope">{{ scopeNote }}</p>
    <form @submit.prevent="add">
      <label for="filter-entry">{{ isTerm ? 'Blocked term' : 'Username' }}</label>
      <div class="entry">
        <input
          id="filter-entry"
          v-model="input"
          class="form-field"
          autocomplete="off"
          :disabled="busy"
        />
        <UiButton type="submit" variant="primary" :disabled="busy || !value || !!validation"
          >Add</UiButton
        >
      </div>
      <p v-if="validation" role="status">{{ validation }}</p>
    </form>
  </div>
  <p v-else-if="!error" role="status">Loading filters…</p>
  <p v-if="error" role="alert">{{ error }}</p>
  <UiButton v-if="error && !saved" @click="load">Retry</UiButton>
</template>

<script setup lang="ts">
import { computed, inject, ref } from 'vue'
import UiButton from '../../ui/UiButton.vue'
import UiIconButton from '../../ui/UiIconButton.vue'
import { chatFiltersKey } from './chatFilters'

const props = defineProps<{ list: 'terms' | 'users' }>()
const { saved, busy, error, save, load } = inject(chatFiltersKey)!
const scopeNote =
  'Applies to every Twitch and Kick channel on this PC. Messages that mention your signed-in account on that platform stay visible.'
const input = ref('')
const isTerm = computed(() => props.list === 'terms')
const value = computed(() => {
  const trimmed = input.value.trim()

  return isTerm.value ? trimmed : trimmed.replace(/^@/, '').toLowerCase()
})
const validation = computed(() => {
  if (!input.value.trim()) return ''
  if (!isTerm.value && !/^[a-z0-9_-]{1,25}$/.test(value.value))
    return 'Enter a Twitch or Kick username.'
  if (saved.value?.[props.list].some((item) => item.toLowerCase() === value.value.toLowerCase()))
    return 'Already on the list.'

  return ''
})

async function add() {
  const filters = saved.value

  if (!filters || !value.value || validation.value) return

  if (await save({ ...filters, [props.list]: [...filters[props.list], value.value] }))
    input.value = ''
}

function remove(item: string) {
  const filters = saved.value

  if (!filters) return

  void save({ ...filters, [props.list]: filters[props.list].filter((entry) => entry !== item) })
}

async function toggleBuiltIn(event: Event) {
  const checkbox = event.currentTarget as HTMLInputElement
  const filters = saved.value

  if (!filters) return

  if (!(await save({ ...filters, weebFilter: checkbox.checked })))
    checkbox.checked = filters.weebFilter
}
</script>

<style scoped>
.filters,
form {
  display: grid;
  gap: var(--space-2);
}

.filters {
  gap: var(--space-2);
}

.filters p {
  margin: 0;
  color: var(--color-text-muted);
  font-size: var(--text-control);
}

.entry,
li {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

ul {
  margin: 0;
  padding: 0;
  list-style: none;
}

li {
  justify-content: space-between;
  padding-block: var(--space-1);
  border-bottom: 1px solid var(--color-divider);
  overflow-wrap: anywhere;
}
.filters > .choice-field {
  padding-bottom: var(--space-4);
  margin-bottom: var(--space-1);
  border-bottom: 1px solid var(--color-divider);
}
.filters .filter-scope {
  font-size: var(--text-caption);
}
li:last-child {
  border-bottom: 0;
}
form {
  gap: var(--space-1);
  padding-top: var(--space-3);
  margin-top: var(--space-1);
  border-top: 1px solid var(--color-divider);
}
</style>
