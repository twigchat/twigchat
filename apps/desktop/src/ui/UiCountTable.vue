<template>
  <table>
    <caption>
      {{ title }}
    </caption>
    <tbody>
      <tr v-for="row in rows" :key="row.key ?? row.name">
        <th scope="row">{{ row.name }}</th>
        <td v-if="bars" class="bar-cell" aria-hidden="true">
          <span class="bar" :style="{ width: `${(row.count / maximum) * 100}%` }"></span>
        </td>
        <td class="count">{{ (formatCount ?? numbers.format)(row.count) }}</td>
      </tr>
      <tr v-if="!rows.length">
        <td class="empty" :colspan="bars ? 3 : 2">{{ emptyText }}</td>
      </tr>
    </tbody>
  </table>
</template>

<script setup lang="ts">
import { computed } from 'vue'

const props = defineProps<{
  title: string
  rows: readonly { key?: string; name: string; count: number }[]
  emptyText: string
  formatCount?: (count: number) => string
  bars?: boolean
}>()
const maximum = computed(() => Math.max(1, ...props.rows.map((row) => row.count)))
const numbers = new Intl.NumberFormat()
</script>

<style scoped>
table {
  width: 100%;
  border-collapse: collapse;
  font-size: var(--text-control);
}

caption {
  margin-block-end: var(--space-2);
  text-align: start;
  font-size: var(--text-control);
  font-weight: 500;
}

th,
td {
  border-block-start: 1px solid var(--color-divider);
  padding-block: var(--space-1);
}

th {
  text-align: start;
  overflow-wrap: anywhere;
  font-weight: 400;
}

.bar-cell {
  width: 40%;
  padding-inline: var(--space-2);
}

.bar {
  display: block;
  height: var(--space-1);
  border-radius: var(--radius-control);
  background: var(--color-count-bar);
}

.count {
  text-align: end;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.empty {
  color: var(--color-text-muted);
}
</style>
