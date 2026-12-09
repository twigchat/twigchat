<template>
  <table>
    <caption>
      {{ numbers.format(total) }}
      {{ total === 1 ? 'message' : 'messages' }}
      sent
    </caption>
    <thead>
      <tr>
        <th
          v-for="day in weekdays"
          :key="day.long"
          scope="col"
          :aria-label="day.long"
          :data-tooltip="day.long"
        >
          {{ day.narrow }}
        </th>
      </tr>
    </thead>
    <tbody>
      <tr v-for="(week, index) in weeks" :key="index">
        <td
          v-for="(day, column) in week"
          :key="column"
          :class="{ active: day && day.count > 0 }"
          :aria-label="day?.label"
          :data-tooltip="day?.label"
        >
          <template v-if="day">
            <time :datetime="day.date" :aria-current="day.date === today ? 'date' : undefined">
              {{ day.number }}
            </time>
            <span v-if="day.date <= today" class="count">{{ numbers.format(day.count) }}</span>
          </template>
        </td>
      </tr>
    </tbody>
  </table>
</template>

<script setup lang="ts">
import { computed } from 'vue'

const props = defineProps<{
  month: string
  today: string
  counts: Readonly<Record<string, number>>
}>()
const numbers = new Intl.NumberFormat()
const dateLabel = new Intl.DateTimeFormat(undefined, { dateStyle: 'long', timeZone: 'UTC' })
const weekday = (length: 'narrow' | 'long') =>
  new Intl.DateTimeFormat(undefined, { weekday: length, timeZone: 'UTC' })
const narrowWeekday = weekday('narrow')
const longWeekday = weekday('long')
const weekdays = Array.from({ length: 7 }, (_, index) => {
  const mondayFirst = Date.UTC(2024, 0, 1 + index)

  return { narrow: narrowWeekday.format(mondayFirst), long: longWeekday.format(mondayFirst) }
})

const days = computed(() => {
  // Use UTC arithmetic to preserve the local calendar dates recorded by the desktop.
  const cursor = new Date(props.month + '-01T00:00:00Z')
  const month = cursor.getUTCMonth()
  const days = []

  while (cursor.getUTCMonth() === month) {
    const date = cursor.toISOString().slice(0, 10)
    const count = props.counts[date] ?? 0
    const label = dateLabel.format(cursor)
    days.push({
      date,
      number: cursor.getUTCDate(),
      count,
      label:
        date > props.today
          ? label
          : `${label}, ${numbers.format(count)} ${count === 1 ? 'message' : 'messages'}`,
    })
    cursor.setUTCDate(cursor.getUTCDate() + 1)
  }

  return days
})
const total = computed(() => days.value.reduce((sum, day) => sum + day.count, 0))
const weeks = computed(() => {
  const firstWeekday = new Date(props.month + '-01T00:00:00Z').getUTCDay()
  const leading = (firstWeekday + 6) % 7

  return Array.from({ length: Math.ceil((leading + days.value.length) / 7) }, (_, week) =>
    Array.from({ length: 7 }, (_, column) => days.value[week * 7 + column - leading]),
  )
})
</script>

<style scoped>
table {
  width: 100%;
  table-layout: fixed;
  border-spacing: 1px;
  text-align: center;
  font-variant-numeric: tabular-nums;
}

caption {
  margin-block-end: var(--space-2);
  text-align: start;
  font-size: var(--text-section);
  font-weight: 500;
}

th,
time {
  color: var(--color-text-muted);
  font-size: var(--text-caption);
  font-weight: 400;
}

td {
  height: 2.75rem;
  padding: var(--space-1) 0;
  vertical-align: top;
  border-block-start: 1px solid var(--color-divider);
}

td:empty {
  border: 0;
}

td.active {
  background: var(--color-calendar-active);
}

.count {
  display: block;
  font-size: var(--text-small);
  overflow-wrap: anywhere;
}

.active .count {
  color: var(--color-calendar-count);
  font-weight: 500;
}

time[aria-current='date'] {
  text-decoration: underline;
  text-underline-offset: 0.12em;
}
</style>
