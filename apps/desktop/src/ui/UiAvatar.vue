<template>
  <span
    class="avatar"
    :class="!profileImage && (placeholder || artwork || 'initial')"
    :aria-hidden="!preview || undefined"
    :role="preview ? 'img' : undefined"
    :aria-label="preview ? `Profile picture for ${name}` : undefined"
    :tabindex="preview ? 0 : undefined"
    :data-tooltip="preview ? name : undefined"
    :data-avatar-preview="preview"
  >
    <img
      v-if="profileImage"
      :key="profileImage"
      :src="profileImage"
      :loading="lazy ? 'lazy' : undefined"
      alt=""
      class="profile-image"
      draggable="false"
      referrerpolicy="no-referrer"
      @error="failedSource = src"
    />
    <img v-else-if="placeholder" :src="userIcon" alt="" class="placeholder" draggable="false" />
    <img v-else-if="artwork === 'okayeg'" :src="okayeg" alt="" draggable="false" />
    <UiIcon v-else-if="artwork" :name="artwork" />
    <template v-else>{{ [...name][0]?.toUpperCase() }}</template>
  </span>
</template>

<script lang="ts">
export type AvatarArtwork = 'okayeg' | 'snail' | 'music'
</script>

<script setup lang="ts">
import { computed, ref } from 'vue'
import okayeg from '../assets/okayeg.png'
import UiIcon from './UiIcon.vue'
import userIcon from './icons/user.svg'

const props = defineProps<{
  name: string
  artwork?: AvatarArtwork
  placeholder?: 'twitch' | 'kick'
  src?: string
  previewSrc?: string
  lazy?: boolean
}>()

const failedSource = ref<string>()
const profileImage = computed(() => (props.src !== failedSource.value ? props.src : undefined))
const preview = computed(() => (profileImage.value ? props.previewSrc : undefined))
</script>

<style scoped>
.avatar {
  display: inline-grid;
  flex: none;
  place-items: center;
  width: 2.5rem;
  aspect-ratio: 1;
  overflow: hidden;
  border-radius: 50%;
  color: var(--color-avatar-ink);
  font-size: 1.4rem;
}

.okayeg {
  background: var(--color-avatar-pond);
}
.snail {
  background: var(--color-avatar-snail);
}
.music {
  background: var(--color-avatar-music);
}
.twitch {
  background: var(--color-avatar-twitch);
}
.kick {
  background: var(--color-avatar-kick);
}
.initial {
  background: var(--color-avatar-fallback);
  color: var(--color-avatar-fallback-text);
}

img {
  display: block;
  width: 90%;
  height: 90%;
  object-fit: contain;
}

.placeholder {
  width: 66.667%;
  height: 66.667%;
}

.profile-image {
  width: 100%;
  height: 100%;
  object-fit: cover;
}
</style>
