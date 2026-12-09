<template>
  <p v-if="error" role="alert">{{ error }}</p>
  <form v-if="saved" @submit.prevent="submit">
    <fieldset :disabled="busy">
      <legend>Message layout</legend>
      <label class="choice-field">
        <input v-model="layout" type="radio" name="message-layout" value="stacked" />
        Stacked
      </label>
      <label class="choice-field">
        <input v-model="layout" type="radio" name="message-layout" value="inline" />
        Inline
      </label>
    </fieldset>
    <label v-if="layout === 'stacked'" class="choice-field">
      <input v-model="showAvatars" type="checkbox" :disabled="busy" />
      Show chat avatars
    </label>
    <label class="choice-field">
      <input v-model="moderatorBadgesOnly" type="checkbox" :disabled="busy" />
      Show only moderator badges
    </label>
    <label>
      Chat font size (%)
      <input
        v-model.number="fontSizePercent"
        class="form-field"
        type="number"
        name="fontSizePercent"
        min="50"
        max="300"
        step="1"
        required
        :disabled="busy"
      />
    </label>
    <label>
      Emote size (%)
      <input
        v-model.number="emoteSizePercent"
        class="form-field"
        type="number"
        name="emoteSizePercent"
        min="50"
        max="300"
        step="1"
        required
        :disabled="busy"
      />
    </label>
    <ol class="sample" aria-label="Message preview">
      <ChatMessage
        v-bind="appearanceSample"
        :appearance="{
          layout,
          showAvatars,
          moderatorBadgesOnly,
          fontSizePercent: Number(fontSizePercent) || 100,
          emoteSizePercent: Number(emoteSizePercent) || 100,
        }"
        hide-actions
      />
    </ol>
    <div class="choice-field">
      <input
        :id="historyId"
        v-model="loadRecentChatHistory"
        type="checkbox"
        :aria-describedby="historyId + '-privacy'"
        :disabled="busy"
      />
      <div>
        <label :for="historyId">Load recent chat history</label>{{ ' ' }}
        <a
          :id="historyId + '-privacy'"
          :href="recentMessagesPrivacy"
          target="_blank"
          rel="noopener noreferrer"
          @click="openLink($event, recentMessagesPrivacy)"
          @auxclick.middle="openLink($event, recentMessagesPrivacy)"
          >(uses external API)</a
        >
      </div>
    </div>
    <p v-if="linkError" role="status">Couldn't open this link in your browser.</p>
    <label>
      Repeat-send interval (ms)
      <input
        v-model.number="repeatIntervalMs"
        class="form-field"
        type="number"
        :min="minRepeatInterval"
        :max="maxChatTimerMs"
        required
        :disabled="busy"
      />
    </label>
    <label>
      <span :id="queueDelayId">Message queue delay (ms)</span>
      <input
        v-model.number="messageQueueDelayMs"
        class="form-field"
        type="number"
        name="messageQueueDelayMs"
        :aria-labelledby="queueDelayId"
        :aria-describedby="queueDelayId + '-hint'"
        min="0"
        :max="maxChatTimerMs"
        required
        :disabled="busy"
      />
      <small :id="queueDelayId + '-hint'">Use 0 to show messages as they arrive.</small>
    </label>
    <UiButton type="submit" variant="primary" :disabled="busy">Save</UiButton>
  </form>
  <UiButton v-else-if="error" @click="load">Retry</UiButton>
  <p v-else role="status">Loading settings…</p>
</template>

<script setup lang="ts">
import { inject, ref, useId, watch } from 'vue'
import UiButton from '../../ui/UiButton.vue'
import { useBrowserLink } from '../../ui/useBrowserLink'
import ChatMessage from '../chat/ChatMessage.vue'
import { recentMessagesPrivacy } from '../chat/recentTwitchMessages'
import { appearanceSample } from '../preview/messages'
import { chatSettingsKey, defaultSettings } from './chatSettings'
import { minRepeatInterval, maxChatTimerMs } from './chatTiming'

const emit = defineEmits<{ close: [] }>()
const { saved, busy, error, load, save } = inject(chatSettingsKey)!
const { openLink, linkError } = useBrowserLink()
const historyId = useId()
const queueDelayId = useId()
const layout = ref(defaultSettings.layout)
const showAvatars = ref(defaultSettings.showAvatars)
const moderatorBadgesOnly = ref(defaultSettings.moderatorBadgesOnly)
const fontSizePercent = ref(defaultSettings.fontSizePercent)
const emoteSizePercent = ref(defaultSettings.emoteSizePercent)
const loadRecentChatHistory = ref(defaultSettings.loadRecentChatHistory)
const repeatIntervalMs = ref(defaultSettings.repeatIntervalMs)
const messageQueueDelayMs = ref(defaultSettings.messageQueueDelayMs)

watch(
  saved,
  (appearance) => {
    if (!appearance) return

    layout.value = appearance.layout
    showAvatars.value = appearance.showAvatars
    moderatorBadgesOnly.value =
      appearance.moderatorBadgesOnly ?? defaultSettings.moderatorBadgesOnly
    fontSizePercent.value = appearance.fontSizePercent ?? defaultSettings.fontSizePercent
    emoteSizePercent.value = appearance.emoteSizePercent ?? defaultSettings.emoteSizePercent
    loadRecentChatHistory.value =
      appearance.loadRecentChatHistory ?? defaultSettings.loadRecentChatHistory
    repeatIntervalMs.value = appearance.repeatIntervalMs
    messageQueueDelayMs.value =
      appearance.messageQueueDelayMs ?? defaultSettings.messageQueueDelayMs
  },
  { immediate: true },
)

async function submit() {
  if (
    await save({
      layout: layout.value,
      showAvatars: showAvatars.value,
      moderatorBadgesOnly: moderatorBadgesOnly.value,
      repeatIntervalMs: repeatIntervalMs.value,
      messageQueueDelayMs: messageQueueDelayMs.value,
      fontSizePercent: fontSizePercent.value,
      emoteSizePercent: emoteSizePercent.value,
      loadRecentChatHistory: loadRecentChatHistory.value,
    })
  )
    emit('close')
}
</script>

<style scoped>
form,
fieldset {
  display: grid;
}
form {
  gap: var(--space-4);
  justify-items: start;
}
fieldset {
  gap: var(--space-2);
  padding: 0;
  margin: 0;
  border: 0;
}
legend {
  margin-bottom: var(--space-2);
  padding: 0;
  font-size: var(--text-control);
  font-weight: 500;
}

.sample {
  justify-self: stretch;
  min-width: 0;
  margin: 0;
  padding: 0;
  list-style: none;
  border: 1px solid var(--color-divider);
  border-radius: var(--radius-control);
  background: var(--color-canvas);
}
</style>
