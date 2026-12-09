import okayeg from '../../assets/okayeg.png'
import type { AvatarArtwork } from '../../ui/UiAvatar.vue'
import type { MessageHighlight } from '../chat/conversation'
import type { MessageFragment } from '../chat/messageFragment'

export interface PreviewMessage {
  user: string
  avatar: AvatarArtwork
  badges?: string[]
  time: string
  text: string
  fragments?: MessageFragment[]
  highlight?: MessageHighlight
}

function withOkayeg(prefix: string): Pick<PreviewMessage, 'text' | 'fragments'> {
  return {
    text: `${prefix} okayeg`,
    fragments: [
      { kind: 'text', text: `${prefix} ` },
      { kind: 'emote', text: 'okayeg', src: okayeg },
    ],
  }
}

export const appearanceSample: PreviewMessage = {
  user: 'pondkeeper',
  badges: ['moderator/1', 'subscriber/1'],
  avatar: 'okayeg',
  time: '19:02',
  ...withOkayeg('A frog for the occasion'),
}

export const previewMessages: Record<AvatarArtwork, PreviewMessage[]> = {
  okayeg: [
    { user: 'pondkeeper', avatar: 'okayeg', time: '19:00', text: 'Evening, chat.' },
    {
      user: 'vinylcat',
      avatar: 'music',
      time: '19:01',
      text: 'Made it just in time for the pond cam.',
    },
    {
      user: 'littlefern',
      avatar: 'snail',
      time: '19:01',
      text: 'First time catching this stream!',
      highlight: 'first-message',
    },
    appearanceSample,
    {
      user: 'littlefern',
      avatar: 'snail',
      time: '19:03',
      ...withOkayeg('There he is'),
      highlight: 'channel-points',
    },
  ],
  snail: [
    {
      user: 'littlefern',
      avatar: 'snail',
      time: '18:42',
      text: 'Last checkpoint before the climb.',
    },
    {
      user: 'pondkeeper',
      avatar: 'okayeg',
      time: '18:42',
      ...withOkayeg('That jump was so close'),
    },
    {
      user: 'vinylcat',
      avatar: 'music',
      time: '18:43',
      text: 'Never seen this route before.',
      highlight: 'first-message',
    },
    {
      user: 'littlefern',
      avatar: 'snail',
      time: '18:44',
      text: 'One more run!',
      highlight: 'channel-points',
    },
  ],
  music: [
    { user: 'vinylcat', avatar: 'music', time: '22:15', text: 'Flipping to the B-side.' },
    { user: 'littlefern', avatar: 'snail', time: '22:15', text: 'Perfect late-night record.' },
    {
      user: 'pondkeeper',
      avatar: 'okayeg',
      time: '22:16',
      ...withOkayeg('Listening from the pond'),
      highlight: 'first-message',
    },
  ],
}
