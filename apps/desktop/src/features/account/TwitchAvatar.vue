<template>
  <UiAvatar :name="name" :artwork="artwork" :src="userId && profiles?.url(userId)" />
</template>

<script setup lang="ts">
import { inject, watch } from 'vue'
import UiAvatar, { type AvatarArtwork } from '../../ui/UiAvatar.vue'
import { profileAvatarsKey } from './profileAvatars'

const props = defineProps<{ userId?: string; name: string; artwork?: AvatarArtwork }>()
const profiles = inject(profileAvatarsKey, undefined)

watch(
  () => props.userId,
  (id, _, onCleanup) => {
    if (id && profiles) onCleanup(profiles.show(id))
  },
  { immediate: true },
)
</script>
