<template>
  <span v-if="status || count" class="badges" :class="{ overlay }">
    <span v-if="status" class="stream-status" :class="{ live: status === 'Live' }">
      {{ overlay && status === 'Live' ? 'LIVE' : status }}
    </span>
    <span v-if="count" class="count">{{ count }}</span>
  </span>
</template>

<script setup lang="ts">
defineProps<{
  status?: 'Live' | 'Offline'
  count?: string
  overlay?: boolean
}>()
</script>

<style scoped>
.badges {
  display: grid;
  flex: none;
  justify-items: end;
  align-content: center;
  gap: var(--space-1);
  margin-inline-start: auto;
  font-size: var(--text-caption);
  font-weight: 500;
  line-height: 1.2;
}

.stream-status,
.count {
  padding: 0 var(--space-1);
  border-radius: var(--radius-control);
}

.stream-status {
  background: var(--color-channel-offline);
  color: var(--color-on-offline);
}

.stream-status.live {
  background: var(--color-channel-live);
  color: var(--color-on-live);
}

.count {
  background: var(--color-channel-count);
  color: var(--color-channel-count-text);
  font-variant-numeric: tabular-nums;
}

.overlay {
  position: absolute;
  inset: 1px var(--space-1);
  pointer-events: none;
  font-size: 0.625rem;
}

.overlay .stream-status,
.overlay .count {
  position: absolute;
  padding-inline: 2px;
  border: 1px solid var(--color-sidebar-surface);
  border-radius: 2px;
}

.overlay .stream-status {
  inset: 0 auto auto 0;
}

.overlay .count {
  inset: auto calc(-1 * var(--space-1)) 0 auto;
  max-width: 100%;
  text-align: end;
  color: var(--color-sidebar-action-text);
}
@scope ([data-view='standard']) {
  .stream-status.live {
    text-transform: uppercase;
  }
  .badges:not(.overlay) .count {
    padding-inline: 0;
    background: transparent;
    color: var(--color-activity-text);
  }
}
</style>
