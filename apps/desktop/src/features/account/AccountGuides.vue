<template>
  <UiButton
    variant="row"
    :aria-expanded="pointsExpanded"
    aria-controls="channel-points-guide"
    @click="pointsExpanded = !pointsExpanded"
  >
    Channel points and drops
  </UiButton>
  <section v-if="pointsExpanded" id="channel-points-guide" aria-label="Channel points and drops">
    <p>
      Because Twitch's API's don't give chat apps any way to get or spend channel points or track
      their progress towards drops, simply reading chat or viewing a stream directly doesn't
      contribute to these rewards.
    </p>
    <p>
      To earn these rewards inside Twigchat regardless - right-click a channel in the sidebar and
      choose its direct twitch.tv URL under "Stream links" section (new chats include this link by
      default). Sign in on the Twitch page as the viewer who should receive these rewards. Each
      saved Twigchat account remembers its own website sign-in.
    </p>
    <p>
      The downside of this approach is that it renders the entire slow Twitch interface where you
      have to click some buttons to hide at least some of it. You can use simple user scripts in
      Twigchat settings to customize its look and behavior - any free AI should help you write your
      own.
    </p>

    <div v-if="channels.length" class="copy-channel">
      <label
        >Channel
        <select v-model="selected" class="form-field" @change="notice = ''">
          <option v-for="channel in channels" :key="channel.id" :value="channel.login">
            {{ channel.login }}
          </option>
        </select>
      </label>
      <UiButton @click="copyUrl">Copy channel URL</UiButton>
      <p v-if="notice" role="status">{{ notice }}</p>
    </div>
  </section>
  <UiButton
    variant="row"
    :aria-expanded="adsExpanded"
    aria-controls="ad-blockers-guide"
    @click="adsExpanded = !adsExpanded"
  >
    Ad blockers
  </UiButton>
  <section v-if="adsExpanded" id="ad-blockers-guide" aria-label="Ad blockers">
    <p>
      Some viewers use Twigchat's User scripts to block Twitch ads with user scripts such as vaft
      from
      <a
        :href="repository"
        target="_blank"
        rel="noopener noreferrer"
        @click="openLink($event, repository)"
        @auxclick.middle="openLink($event, repository)"
        >TwitchAdSolutions</a
      >. Please leave ads on to support creators though!
    </p>
    <p v-if="linkError" role="status">Couldn't open this link in your browser.</p>
  </section>
</template>

<script setup lang="ts">
import { ref, watch } from 'vue'
import UiButton from '../../ui/UiButton.vue'
import { useBrowserLink } from '../../ui/useBrowserLink'
import type { JoinedChannel } from '../home/useJoinedChannels'

const props = defineProps<{ channels: JoinedChannel[] }>()
const pointsExpanded = ref(false)
const adsExpanded = ref(false)
const repository = 'https://github.com/ryanbr/TwitchAdSolutions'
const { openLink, linkError } = useBrowserLink()
const selected = ref('')
const notice = ref('')

watch(
  () => props.channels,
  (channels) => {
    if (!channels.some((channel) => channel.login === selected.value)) {
      selected.value = channels[0]?.login ?? ''
      notice.value = ''
    }
  },
  { immediate: true },
)

async function copyUrl() {
  const url = `https://www.twitch.tv/${selected.value}`

  try {
    await navigator.clipboard.writeText(url)
    notice.value = 'Channel URL copied.'
  } catch {
    notice.value = `Copy this URL manually: ${url}`
  }
}
</script>

<style scoped>
.copy-channel {
  display: grid;
  gap: var(--space-2);
}
.copy-channel button {
  justify-self: start;
}
.copy-channel > label {
  display: grid;
  min-width: 0;
  gap: var(--space-1);
}
</style>
