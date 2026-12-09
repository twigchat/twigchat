<template>
  <p v-if="!desktop">Open the Windows app to see your chat statistics.</p>
  <div v-else class="statistics">
    <div class="controls">
      <p>All accounts on this PC</p>
      <UiButton :disabled="busy" @click="load">{{ error ? 'Retry' : 'Refresh' }}</UiButton>
    </div>
    <p v-if="error" role="alert">{{ error }}</p>
    <p v-else-if="busy && !statistics" role="status">Loading statistics…</p>
    <template v-if="statistics">
      <UiCountTable
        title="Time in focused chats (all time)"
        :rows="focusedChats"
        :format-count="formatDuration"
        :empty-text="
          statistics.focusedTime
            ? 'No focused chat time recorded yet.'
            : 'Focused chat time is unavailable.'
        "
      />
      <label class="period">
        Message activity
        <select v-model="period" class="form-field">
          <option value="week">Last 7 days</option>
          <optgroup label="Monthly calendar">
            <option v-for="month in months" :key="month" :value="month">
              {{ monthLabel.format(new Date(month + '-01T00:00:00Z')) }}
            </option>
          </optgroup>
        </select>
      </label>
      <UiCountTable
        v-if="period === 'week'"
        title="Messages sent (last 7 days)"
        :rows="days"
        empty-text="No messages recorded in the last 7 days."
        bars
      />
      <UiActivityCalendar
        v-else
        :month="period"
        :today="today"
        :counts="statistics.messagesByDay"
      />
      <UiCountTable
        title="Most-used emotes (all time)"
        :rows="statistics.favoriteEmotes"
        empty-text="No emotes recorded yet."
      />
    </template>
  </div>
</template>

<script setup lang="ts">
import { invoke, isTauri } from '@tauri-apps/api/core'
import { computed, onMounted, ref, shallowRef } from 'vue'
import UiActivityCalendar from '../../ui/UiActivityCalendar.vue'
import UiButton from '../../ui/UiButton.vue'
import UiCountTable from '../../ui/UiCountTable.vue'

interface Statistics {
  focusedTime: {
    byChannel: Record<string, { login: string; ms: number }>
    earlierMs: number
  } | null
  days: { date: string; count: number }[]
  messagesByDay: Record<string, number>
  favoriteEmotes: { name: string; count: number }[]
}

const desktop = isTauri()
const statistics = shallowRef<Statistics>()
const busy = ref(false)
const error = ref('')
const focusedChats = computed(() => {
  const time = statistics.value?.focusedTime

  if (!time) return []

  const rows = Object.entries(time.byChannel)
    .map(([key, chat]) => ({
      key,
      name: '#' + chat.login,
      count: chat.ms,
    }))
    .sort((a, b) => b.count - a.count || a.name.localeCompare(b.name))

  if (time.earlierMs > 0)
    rows.push({ key: 'earlier', name: 'Before per-chat tracking', count: time.earlierMs })

  return rows
})

function formatDuration(milliseconds: number) {
  const minutes = Math.floor(milliseconds / 60_000)

  if (minutes === 0) return milliseconds > 0 ? 'Less than 1 min' : '0 min'
  if (minutes < 60) return `${minutes} min`

  return `${Math.floor(minutes / 60)} h ${minutes % 60} min`
}

const period = ref('week')
const today = computed(() => statistics.value?.days[0]?.date ?? '')
const monthLabel = new Intl.DateTimeFormat(undefined, {
  month: 'long',
  year: 'numeric',
  timeZone: 'UTC',
})
const months = computed(() => {
  if (!statistics.value || !today.value) return []

  const dates = [today.value, ...Object.keys(statistics.value.messagesByDay)]

  return [...new Set(dates.map((date) => date.slice(0, 7)))].sort().reverse()
})
const dayLabel = new Intl.DateTimeFormat(undefined, {
  weekday: 'short',
  day: 'numeric',
  month: 'short',
  timeZone: 'UTC',
})
const days = computed(() => {
  const saved = statistics.value?.days

  if (!saved?.some((day) => day.count > 0)) return []

  // Rust supplies calendar dates in the viewer's local zone. Format their date fields as-is.
  return saved.map(({ date, count }, index) => ({
    name: index === 0 ? 'Today' : dayLabel.format(new Date(date + 'T00:00:00Z')),
    count,
  }))
})

async function load() {
  if (busy.value) return

  busy.value = true
  error.value = ''
  try {
    statistics.value = await invoke<Statistics>('get_chat_statistics')

    if (period.value !== 'week' && !months.value.includes(period.value)) period.value = 'week'
  } catch {
    error.value = "Couldn't read statistics on this PC."
  } finally {
    busy.value = false
  }
}

onMounted(() => {
  if (desktop) void load()
})
</script>

<style scoped>
.statistics {
  display: grid;
  gap: var(--space-4);
  min-width: 0;
}

.statistics p {
  margin: 0;
}

.controls {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  color: var(--color-text-muted);
  font-size: var(--text-control);
}

.period {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  align-items: center;
  gap: var(--space-2);
  font-size: var(--text-control);
}
.controls > p {
  font-size: var(--text-caption);
}
</style>
