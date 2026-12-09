<template>
  <section aria-labelledby="archive-label" class="history">
    <label id="archive-label" for="archive-period">Chat history</label>
    <select id="archive-period" class="form-field" v-model="period">
      <option value="today">Today</option>
      <option v-for="month in available" :key="month" :value="month">{{ month }}</option>
    </select>
    <div
      ref="scrollport"
      class="archive-scroll"
      :tabindex="hasMessages ? 0 : undefined"
      aria-label="Archived chat messages"
      role="region"
    >
      <p v-if="error" role="alert">
        Couldn't load chat history. <UiButton variant="text" @click="retry++">Retry</UiButton>
      </p>
      <p v-else-if="loading" role="status">Loading chat history…</p>
      <p v-else-if="!hasMessages">
        No archived messages {{ period === 'today' ? 'today' : 'this month' }}.
      </p>
      <template v-else>
        <UiButton v-if="rows.length > limit" @click="showOlder">Show older messages</UiButton>
        <ol>
          <ChatMessage
            v-for="line in visible"
            :key="line.id"
            v-bind="chatMessageProps(line, period !== 'today')"
            :appearance="appearance"
            @mention="emit('mention', $event)"
            hide-actions
          />
        </ol>
      </template>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed, nextTick, ref, shallowRef, useTemplateRef, watch } from 'vue'
import UiButton from '../../ui/UiButton.vue'
import { useSavedChatSettings } from '../settings/chatSettings'
import ChatMessage from './ChatMessage.vue'
import { chatMessageProps } from './chatMessageProps'
import type { Chatter, ChannelHistory, ChatLine } from './conversation'
import { channelArchive, todayRange } from './lurkology'

const props = defineProps<{ channel: ChannelHistory; login: string; user: Chatter }>()
const emit = defineEmits<{ mention: [login: string] }>()
const archive = computed(() => channelArchive(props.channel.login, props.login, props.user))
const appearance = useSavedChatSettings()
const available = ref<string[]>()
const period = ref('today')
const rows = shallowRef<ChatLine[]>([])
const retry = ref(0)
const limit = ref(100)
const loading = ref(true)
const error = ref(false)
const scrollport = useTemplateRef('scrollport')
const hasMessages = computed(() => !loading.value && rows.value.length > 0)
const visible = computed(() => rows.value.slice(-limit.value).map(props.channel.archivedMessage))

watch(
  [scrollport, hasMessages],
  ([view, ready], _, cleanup) => {
    if (!view || !ready) return

    let following = true
    const follow = () => {
      if (following) view.scrollTop = view.scrollHeight
    }
    const onScroll = () => {
      following = view.scrollHeight - view.clientHeight - view.scrollTop <= 1
    }
    const observer = new ResizeObserver(follow)
    observer.observe(view)
    observer.observe(view.querySelector('ol')!)
    view.addEventListener('scroll', onScroll)
    follow()
    cleanup(() => {
      observer.disconnect()
      view.removeEventListener('scroll', onScroll)
    })
  },
  { flush: 'post' },
)

async function showOlder() {
  const view = scrollport.value
  const first = view?.querySelector('li')
  if (!view || !first) return

  const top = first.getBoundingClientRect().top
  limit.value += 100
  await nextTick()
  view.scrollTop += first.getBoundingClientRect().top - top
}

watch(
  [archive, period, retry],
  async ([source, selected], previous, onCleanup) => {
    const controller = new AbortController()
    const { signal } = controller
    onCleanup(() => controller.abort())
    loading.value = true
    error.value = false
    rows.value = []
    limit.value = 100
    if (previous[0] !== source) available.value = undefined

    try {
      const index = available.value ?? (await source.available(signal))
      if (signal.aborted) return
      available.value = index
      const day = todayRange(new Date())
      const months =
        selected === 'today' ? index.filter((month) => day.months.has(month)) : [selected]
      const result = (
        await Promise.all(months.sort().map((month) => source.messages(month, signal)))
      ).flat()
      if (!signal.aborted)
        rows.value =
          selected === 'today'
            ? result.filter(
                (row) =>
                  Date.parse(row.timestamp) >= day.start && Date.parse(row.timestamp) < day.end,
              )
            : result
    } catch {
      if (!signal.aborted) error.value = true
    } finally {
      if (!signal.aborted) loading.value = false
    }
  },
  { immediate: true },
)
</script>

<style scoped>
.history {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}
.history > :is(label, select) {
  flex: none;
}
p,
ol {
  margin: 0;
}
ol {
  list-style: none;
  padding: 0;
}
.archive-scroll {
  flex: 1;
  min-block-size: var(--space-6);
  overflow: auto;
  overscroll-behavior: contain;
  scrollbar-gutter: stable;
}
</style>
