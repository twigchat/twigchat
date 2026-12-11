<template>
  <AppDialog title="Emotes" @close="emit('close')">
    <label class="search-field">
      <UiIcon name="search" />
      <input
        v-model="query"
        type="search"
        aria-label="Filter emotes"
        placeholder="Filter emotes"
        data-dialog-initial-focus
      />
    </label>
    <div v-show="groups.length" class="results">
      <section v-for="group in groups" :key="group.provider" :aria-label="group.provider">
        <h3>
          <button
            type="button"
            :aria-expanded="!collapsed.has(group.provider)"
            @click="toggle(group.provider)"
          >
            {{ group.provider }}
          </button>
        </h3>
        <div v-if="!collapsed.has(group.provider)" class="tiles">
          <UiButton
            v-for="emote in group.emotes"
            :key="emote.text"
            v-memo="[emote, nearby.has(emote.text)]"
            v-observe-tile="emote.kind === 'emote' ? emote.text : ''"
            :variant="emote.kind === 'emoji' ? 'emoji-tile' : 'tile'"
            data-emote-preview-group
            :data-tooltip="
              emote.kind === 'emoji' ? emote.label : emoteTooltip(emote, group.provider)
            "
            :aria-label="emote.kind === 'emoji' ? emote.label : emote.text"
            @click="emit('pick', emote.text)"
          >
            <span v-if="emote.kind === 'emoji'" aria-hidden="true">{{ emote.text }}</span>
            <InlineEmote
              v-else-if="nearby.has(emote.text)"
              :emote="emote"
              :provider="group.provider"
            />
          </UiButton>
        </div>
      </section>
    </div>
    <p v-if="!groups.length" role="status">
      {{ query ? 'No matching emotes.' : 'No emotes available.' }}
    </p>
  </AppDialog>
</template>

<script setup lang="ts">
import {
  computed,
  onBeforeUnmount,
  reactive,
  ref,
  shallowRef,
  watch,
  type ObjectDirective,
} from 'vue'
import AppDialog from '../../ui/AppDialog.vue'
import UiButton from '../../ui/UiButton.vue'
import UiIcon from '../../ui/UiIcon.vue'
import { emoteTooltip } from './emoteTooltip'
import InlineEmote from './InlineEmote.vue'
import type { EmoteGroup } from './draft'
import type { UnicodeEmoji } from './emojiCatalogue'

const props = defineProps<{ catalogue: EmoteGroup[] }>()
const emit = defineEmits<{ close: []; pick: [name: string] }>()
const query = ref('')
const emojis = shallowRef<UnicodeEmoji[]>([])
const collapsed = reactive(new Set<string>(['Emoji']))
const nearby = reactive(new Set<string>())
let observer: IntersectionObserver | undefined

void import('./emojiCatalogue').then(({ emojiCatalogue }) => {
  emojis.value = emojiCatalogue
})

watch(query, (value) => {
  if (value.trim()) collapsed.delete('Emoji')
})

const vObserveTile: ObjectDirective<HTMLButtonElement, string> = {
  mounted(button, { value: name }) {
    if (!name) return

    if (typeof IntersectionObserver === 'undefined') {
      nearby.add(name)
      return
    }

    // Keep every button reachable by keyboard. Limit artwork to the scrollport and two extra rows.
    observer ??= new IntersectionObserver(
      (entries) => {
        for (const { target, isIntersecting } of entries) {
          const label = target.getAttribute('aria-label')
          if (!label || !target.isConnected) continue

          if (isIntersecting) nearby.add(label)
          else nearby.delete(label)
        }
      },
      { root: button.closest('.results'), rootMargin: '96px 0px' },
    )
    observer.observe(button)
  },
  beforeUnmount(button, { value: name }) {
    observer?.unobserve(button)
    nearby.delete(name)
  },
}

onBeforeUnmount(() => observer?.disconnect())

function toggle(provider: string) {
  if (!collapsed.delete(provider)) collapsed.add(provider)
}
const groups = computed(() => {
  const filter = query.value.trim().toLowerCase()

  return [...props.catalogue, { provider: 'Emoji', emotes: emojis.value }]
    .map(({ provider, emotes }) => ({
      provider,
      emotes: filter
        ? emotes.filter(
            (emote) =>
              emote.text.toLowerCase().includes(filter) ||
              (emote.kind === 'emoji' && emote.search.includes(filter)),
          )
        : emotes,
    }))
    .filter((group) => group.emotes.length)
})
</script>

<style scoped>
.results {
  max-height: 50dvh;
  overflow: auto;
  padding: var(--space-1);
}
h3 {
  margin: var(--space-3) 0 var(--space-1);
  color: var(--color-text-muted);
  font-size: var(--text-small);
}
.tiles {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(var(--emote-tile-size), 1fr));
  gap: var(--space-1);
}
h3 button {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  width: 100%;
  padding: var(--space-1) 0;
  background: transparent;
  border: 0;
  color: inherit;
  font: inherit;
  cursor: pointer;
}
h3 button::before {
  content: '';
  width: 0.5em;
  height: 0.5em;
  border-right: 1px solid currentColor;
  border-bottom: 1px solid currentColor;
  transform: rotate(-45deg);
}
h3 button[aria-expanded='true']::before {
  transform: rotate(45deg);
}
</style>
