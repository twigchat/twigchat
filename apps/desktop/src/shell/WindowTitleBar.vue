<template>
  <header class="title-bar">
    <div class="window-brand" data-tauri-drag-region="deep">
      <img :src="okayeg" alt="" width="20" height="20" draggable="false" />
      <span>Twigchat</span>
    </div>

    <UiButton
      v-if="readyVersion"
      variant="caption"
      :disabled="installing"
      :data-tooltip="updateTooltip"
      @click="install"
    >
      {{ installing ? 'Updating...' : 'Restart to update' }}
    </UiButton>
    <div class="window-controls">
      <CaptionButton label="Minimize" :icon="minimizeIcon" @click="getCurrentWindow().minimize()" />
      <CaptionButton
        label="Minmaximize"
        :icon="maximizeIcon"
        @click="getCurrentWindow().toggleMaximize()"
      />
      <CaptionButton label="Close" :icon="closeIcon" close @click="getCurrentWindow().close()" />
    </div>
  </header>
</template>

<script setup lang="ts">
import { getCurrentWindow } from '@tauri-apps/api/window'
import { isTauri } from '@tauri-apps/api/core'
import { computed } from 'vue'

import okayeg from '../assets/okayeg.png'
import CaptionButton from './CaptionButton.vue'
import closeIcon from './icons/close.svg'
import maximizeIcon from './icons/maximize.svg'
import minimizeIcon from './icons/minimize.svg'
import UiButton from '../ui/UiButton.vue'
import { useAppUpdates } from './useAppUpdates'

const { readyVersion, installing, error, install } = useAppUpdates(
  isTauri() && import.meta.env.PROD,
)
const updateTooltip = computed(
  () => error.value || `Version ${readyVersion.value} is ready. Restarting clears unsent drafts.`,
)
</script>

<style scoped>
.title-bar {
  display: flex;
  height: var(--title-bar-height);
  background: var(--color-chrome);
  user-select: none;
}

.window-brand {
  display: flex;
  flex: 1;
  align-items: center;
  gap: var(--space-2);
  padding-inline: var(--space-2);
  font-size: var(--text-control);
  font-weight: 500;
}

.window-controls {
  display: flex;
}
</style>
