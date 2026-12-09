<template>
  <UiButton
    variant="row"
    :data-tooltip-image="stream?.thumbnail"
    :data-tooltip-started-at="stream?.live ? stream.startedAt : undefined"
    :data-tooltip="stream ? labels.tooltip : undefined"
  >
    <UiAvatar :name="name" :src="channel.avatarUrl" :artwork="artwork" />
    <span class="identity">
      <strong>{{ name }}</strong>
      <span v-if="name.toLowerCase() !== channel.login">@{{ channel.login }}</span>
      <span v-if="subtitle || labels.subtitle">{{ subtitle || labels.subtitle }}</span>
    </span>
    <slot>
      <UiChannelBadges :status="labels.status" :count="labels.count" />
    </slot>
  </UiButton>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import UiAvatar, { type AvatarArtwork } from '../../ui/UiAvatar.vue'
import UiButton from '../../ui/UiButton.vue'
import UiChannelBadges from '../../ui/UiChannelBadges.vue'
import { streamLabels } from './streamLabels'
import type { StreamDetails } from './channelStream'

const props = defineProps<{
  channel: { login: string; displayName?: string; avatarUrl?: string }
  artwork?: AvatarArtwork
  subtitle?: string
  stream?: StreamDetails
}>()
const name = computed(() => props.channel.displayName || props.channel.login)
const labels = computed(() => streamLabels(name.value, props.stream))
</script>

<style scoped>
.identity {
  display: grid;
  min-width: 0;
}

strong,
.identity > span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

strong {
  font-size: var(--text-control);
  font-weight: 500;
}

.identity > span {
  color: var(--color-text-muted);
  font-size: var(--text-caption);
}
@media (max-width: 400px) {
  .row {
    column-gap: var(--space-2);
  }
}
</style>
