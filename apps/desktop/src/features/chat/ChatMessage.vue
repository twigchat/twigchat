<template>
  <li
    :inert="!identity.ready"
    :aria-hidden="!identity.ready || undefined"
    class="message"
    :style="[chatScales(appearance), { '--twitch-sender-color': senderColor }]"
    :class="[
      !deleted && highlight,
      {
        deleted,
        inline,
        action,
        preparing: !identity.ready,
        'with-avatar': hasAvatar,
        'avatar-aligned-notice': system && showAvatar,
        'viewer-mention': !deleted && mentioned,
      },
    ]"
    :aria-description="!deleted && mentioned ? 'Mentions you' : description"
    :data-tooltip="description"
    @contextmenu="selectForCopy"
  >
    <div v-if="notice || system" class="system-message">
      <template v-for="(part, index) in noticeParts" :key="index">
        <button
          v-if="part.chatter"
          class="sender"
          type="button"
          :aria-label="`View profile for ${part.text}`"
          @click="emit('profile', part.chatter)"
        >
          {{ part.text }}
        </button>
        <span v-else>{{ part.text }}</span>
      </template>
    </div>
    <button
      v-if="hasAvatar && interactive"
      type="button"
      class="profile-photo"
      :aria-label="`Open profile for ${user}`"
      @click="emit('profile')"
    >
      <UiAvatar :src="identity.avatar" :name="user" :artwork="avatar" />
    </button>
    <UiAvatar v-else-if="hasAvatar" :src="identity.avatar" :name="user" :artwork="avatar" />
    <div v-if="!system">
      <header>
        <time v-if="inline">{{ time }}</time>
        <ReplyContext v-if="inline && replyParent" :parent="replyParent" />
        <ChatBadge
          v-for="badge in identity.badges"
          :key="badge.key"
          :badge="badge.key"
          :artwork="badge.artwork"
        />
        <ChatBadge
          v-for="badge in visibleKickBadges"
          :key="badge.kind"
          :badge="badge.kind"
          :text="badge.text"
          :kick-moderator="badge.kind === 'moderator'"
        />
        <strong :class="avatar" :style="{ '--twitch-sender-color': senderColor }">
          <button
            v-if="interactive"
            class="sender"
            type="button"
            :aria-label="`View profile for ${user}`"
            @click="emit('profile')"
          >
            {{ inline ? user + ':' : user }}
          </button>
          <template v-else>{{ inline ? user + ':' : user }}</template>
        </strong>
        <time v-if="!inline">{{ time }}</time>
        <ReplyContext v-if="!inline && replyParent" :parent="replyParent" />
      </header>
      <p v-if="identity.ready && displayFragments">
        <template v-for="(fragment, index) in displayFragments" :key="index">
          <InlineEmote v-if="fragment.kind === 'emote'" :emote="fragment" />
          <InlineEmoteStack v-else-if="fragment.kind === 'stack'" :stack="fragment" />
          <ChatGif
            v-else-if="fragment.kind === 'gif'"
            :src="fragment.src"
            :caption="fragment.text"
          />
          <a
            v-else-if="fragment.kind === 'link'"
            :href="fragment.href"
            target="_blank"
            rel="noopener noreferrer"
            @click="openLink($event, fragment.href)"
            @auxclick.middle="openLink($event, fragment.href)"
            >{{ fragment.text }}</a
          >
          <button
            v-else-if="fragment.kind === 'mention' && (interactive || hideActions)"
            type="button"
            class="mention"
            @click="emit('mention', fragment.login)"
          >
            {{ fragment.text }}
          </button>
          <template v-else>{{ fragment.text }}</template>
        </template>
      </p>
      <p v-else>{{ text }}</p>
      <small v-if="linkError" role="status">Couldn't open this link in your browser.</small>
    </div>
    <div v-if="!system && !hideActions" class="message-actions">
      <UiIconButton
        icon="copy"
        compact
        :label="`Copy ${user}'s message to draft`"
        data-tooltip="Copy to draft"
        @click="emit('copy', text)"
      />
      <UiIconButton
        v-if="canReply && !deleted"
        icon="reply"
        compact
        :label="`Reply to ${user}'s message`"
        data-tooltip="Reply"
        @click="emit('reply')"
      />
    </div>
  </li>
</template>

<script setup lang="ts">
import { computed, inject, onMounted, watch } from 'vue'
import { chatScales } from '../settings/chatSettings'
import { viewerMentionKey } from './viewerMention'
import { useBrowserLink } from '../../ui/useBrowserLink'
import type { AvatarArtwork } from '../../ui/UiAvatar.vue'
import UiAvatar from '../../ui/UiAvatar.vue'
import { useMessageIdentity } from './useMessageIdentity'
import UiIconButton from '../../ui/UiIconButton.vue'
import ChatBadge from './ChatBadge.vue'
import ChatGif from './ChatGif.vue'
import InlineEmote from './InlineEmote.vue'
import InlineEmoteStack from './InlineEmoteStack.vue'
import ReplyContext from './ReplyContext.vue'
import type { Chatter, MessageHighlight, NoticeChatter, ReplyParent } from './conversation'
import type { MessageFragment } from './messageFragment'
import { chatBody } from './chatLinks'
import type { ChatAppearance } from '../settings/chatSettings'
import { noticeText } from './noticeText'

const props = defineProps<{
  awaitingEcho?: boolean
  interactive?: boolean
  user: string
  senderId?: string
  kick?: boolean
  senderAvatarUrl?: string
  kickBadges?: readonly { kind: string; text: string; count?: number }[]
  mentionedUserIds?: readonly string[]
  time: string
  text: string
  appearance: ChatAppearance
  hideActions?: boolean
  avatar?: AvatarArtwork
  senderColor?: string
  action?: boolean
  badges?: readonly string[]
  highlight?: MessageHighlight
  notice?: string
  noticeChatters?: readonly NoticeChatter[]
  system?: boolean
  fragments?: readonly MessageFragment[]
  deleted?: boolean
  canReply?: boolean
  replyParent?: ReplyParent
}>()
const emit = defineEmits<{
  copy: [text: string]
  reply: []
  profile: [user?: Chatter]
  mention: [login: string]
  present: [waitedForArtwork: boolean]
}>()
const displayFragments = computed(() => chatBody(props.text, props.fragments, props.kick))
const noticeParts = computed(() => {
  const { notice, system, text, interactive, noticeChatters } = props
  const parts = noticeText(notice ?? text, interactive ? noticeChatters : undefined)

  if (system && notice && text.startsWith(notice) && text.length > notice.length)
    parts.push({ text: text.slice(notice.length) })

  return parts
})
const mentionsViewer = inject(viewerMentionKey, undefined)
const mentioned = computed(() => mentionsViewer?.value?.(props))
function selectForCopy(event: MouseEvent) {
  const target = event.target
  const row = event.currentTarget
  const selection = window.getSelection()
  if (
    !(row instanceof HTMLElement) ||
    !(target instanceof Element) ||
    target.closest('a, img, button') ||
    !selection?.isCollapsed
  )
    return

  const body = row.querySelector('p')
  if (body) selection.selectAllChildren(body)
}
const { linkError, openLink } = useBrowserLink()
const inline = computed(() => props.appearance.layout === 'inline')
const showAvatar = computed(() => !inline.value && props.appearance.showAvatars)
const visibleKickBadges = computed(() =>
  props.kickBadges?.filter(
    (badge) => !props.appearance.moderatorBadgesOnly || badge.kind === 'moderator',
  ),
)
const identity = useMessageIdentity(
  () =>
    showAvatar.value && props.senderId && /^\d+$/.test(props.senderId) ? props.senderId : undefined,
  () =>
    props.appearance.moderatorBadgesOnly
      ? props.badges?.filter((badge) => badge.split('/')[0] === 'moderator')
      : props.badges,
  () => !!props.awaitingEcho && (!props.kick || !props.senderColor),
  () => (showAvatar.value && props.kick ? props.senderAvatarUrl : undefined),
  () => !!props.kick,
)
const hasAvatar = computed(() => showAvatar.value && !props.system)
if (props.interactive) {
  if (identity.value.ready) onMounted(() => emit('present', false))
  else
    watch(
      () => identity.value.ready,
      () => emit('present', true),
      { once: true },
    )
}
const description = computed(() => {
  if (props.deleted) return 'Deleted message'
  if (props.highlight === 'first-message') return 'First message in this channel'
  if (props.highlight === 'channel-points') return 'Highlighted with Channel Points'
})
</script>

<style scoped>
.sender,
.mention,
.profile-photo {
  padding: 0;
  border: 0;
  background: transparent;
  color: inherit;
  font: inherit;
  cursor: pointer;
}
.profile-photo {
  display: grid;
  border-radius: 50%;
}
.sender:hover {
  text-decoration: underline;
}
.message {
  position: relative;
  padding: var(--space-2);
  font-size: calc(var(--chat-message-font-size) * var(--chat-font-scale));
  border-radius: var(--radius-control);
  overflow-wrap: anywhere;
}

.message.preparing {
  visibility: hidden;
  height: 0;
  padding: 0;
  overflow: hidden;
}

.with-avatar {
  display: grid;
  grid-template-columns: var(--chat-avatar-size) minmax(0, 1fr);
  align-items: start;
  gap: var(--space-2);
}

.avatar-aligned-notice {
  padding-inline-start: calc(var(--space-2) * 2 + var(--chat-avatar-size));
}

.system-message {
  grid-column: 2;
  color: var(--color-quiet);
  font-size: calc(var(--text-small) * var(--chat-font-scale));
  white-space: pre-wrap;
}

.with-avatar > .system-message + * {
  grid-column: 1;
  grid-row: 2;
}

.message .avatar {
  width: var(--chat-avatar-size);
  font-size: 1.125rem;
}
.first-message {
  background: var(--color-first-message);
}
.channel-points {
  background: var(--color-highlighted-message);
}
.viewer-mention {
  background: var(--color-viewer-mention);
}

header {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-2);
  align-items: center;
  min-height: calc(var(--chat-metadata-height) * var(--chat-font-scale));
  line-height: calc(var(--chat-metadata-height) * var(--chat-font-scale));
}
header:has(.reply-context) {
  flex-wrap: nowrap;
  white-space: nowrap;
}
header:has(.reply-context) strong {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}
header:has(.reply-context) time {
  flex: none;
}
header :deep(.reply-context) {
  flex: 1 1 0;
  min-width: 0;
}
strong {
  color: var(--twitch-sender-color, var(--color-chat-name-default));
  font-size: calc(var(--chat-name-size) * var(--chat-font-scale));
  font-weight: 500;
}
strong.okayeg {
  color: var(--color-chat-name-pond);
}
strong.snail {
  color: var(--color-chat-name-snail);
}
strong.music {
  color: var(--color-chat-name-music);
}
time {
  color: var(--color-quiet);
  font-size: calc(var(--text-caption) * var(--chat-font-scale));
}

p {
  margin: 0;
  font-size: inherit;
  white-space: pre-wrap;
}
.message.action:not(.deleted) :is(p, a, .mention) {
  color: var(--twitch-sender-color, var(--color-chat-action-default));
}

.mention {
  color: var(--color-link);
  text-decoration: underline;
}
a {
  /* Include the line's leading in the hit area of each wrapped URL fragment. */
  padding-block: var(--chat-link-padding-block);
}
.inline {
  padding-block: var(--space-1);
}

.inline header,
.inline p {
  display: inline;
}

.inline header:has(.reply-context) {
  display: inline-flex;
  gap: var(--space-1);
  max-width: 100%;
  vertical-align: baseline;
}
.inline header:has(.reply-context) > * {
  margin-inline-end: 0;
}
.inline time,
.inline .chat-badge,
.inline header {
  margin-inline-end: var(--space-1);
}

.message.deleted {
  background-color: var(--color-deleted-surface);
}
.message.deleted :is(strong, time, p, a, .mention),
.message.deleted :deep(.reply-context) {
  color: var(--color-chat-message-deleted);
}

.message-actions {
  position: absolute;
  top: var(--space-1);
  right: var(--space-1);
  display: flex;
  gap: var(--space-1);
  opacity: 0;
}

.message:hover .message-actions,
.message-actions:focus-within {
  opacity: 1;
}
@scope ([data-view='standard']) {
  .message {
    border-radius: 0;
  }
  .message time,
  .message :deep(.reply-context) {
    color: var(--color-text-muted);
    font-size: calc(var(--text-caption) * var(--chat-font-scale));
  }
  time {
    font-variant-numeric: tabular-nums;
  }
  .message :is(a, .mention) {
    text-underline-offset: 0.14em;
  }
  .message.channel-points::before {
    content: '';
    position: absolute;
    inset-block: var(--space-1);
    inset-inline-start: 0;
    border-inline-start: 2px solid var(--okayeg-orange);
    pointer-events: none;
  }
  .message-actions .icon-button {
    box-shadow: inset 0 0 0 1px var(--color-divider);
  }
}
</style>
