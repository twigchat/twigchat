import { Channel, invoke, isTauri } from '@tauri-apps/api/core'
import { computed, onMounted, ref, shallowRef } from 'vue'

import { useBrowserSignIn, type DevicePrompt, type LinkDelivery } from './useBrowserSignIn'

interface Viewer {
  id: string
  login: string
  canReadEmotes?: boolean
  canWhisper?: boolean
}

export interface EmoteGrant {
  viewerId: string
  generation: number
}

export type AccountStatus =
  | { kind: 'checking' }
  | { kind: 'signed-out' }
  | { kind: 'reauthorization-required' }
  | { kind: 'signed-in'; viewer: Viewer }
  | { kind: 'retrying'; viewer: Viewer | null }

export type ChannelAccess = (
  | { kind: 'cached' }
  | { kind: 'guest'; generation: number }
  | { kind: 'viewer'; viewerId: string; viewerLogin: string; generation: number }
) & { platform?: 'twitch' | 'kick' }

const cachedAccess = { kind: 'cached' } as const

export type AccountUpdate = AccountStatus & { generation: number }

function requestSignIn(
  delivery: LinkDelivery,
  ready: (device?: DevicePrompt) => void,
): Promise<AccountUpdate> {
  if (delivery === 'qr') {
    return invoke<AccountUpdate>('twitch_device_sign_in', {
      onDeviceReady: new Channel<DevicePrompt>(ready),
    })
  }

  const onLinkCopied = new Channel<null>(() => ready())

  return invoke<AccountUpdate>('copy_sign_in_link', { onLinkCopied })
}

export function useTwitchAccount() {
  const status = shallowRef<AccountUpdate | { kind: 'unavailable' | 'desktop-only' }>({
    kind: 'checking',
    generation: 0,
  })
  const { step, consentPending, start, cancelSignIn } = useBrowserSignIn(() =>
    invoke('cancel_sign_in'),
  )
  const removing = ref(false)
  const removalError = ref('')
  const browserViewerId = computed(() => {
    const current = status.value

    if (current.kind === 'checking') return undefined

    return 'viewer' in current ? (current.viewer?.id ?? null) : null
  })
  const access = computed<ChannelAccess>((previous) => {
    const current = status.value

    if (current.kind === 'signed-out') {
      if (previous?.kind === 'guest' && previous.generation === current.generation) return previous

      return { kind: 'guest', generation: current.generation }
    }
    if (current.kind !== 'signed-in' && current.kind !== 'retrying') return cachedAccess
    if (
      previous?.kind === 'viewer' &&
      current.viewer?.id === previous.viewerId &&
      current.viewer.login === previous.viewerLogin &&
      current.generation === previous.generation
    )
      return previous
    if (current.kind === 'signed-in')
      return {
        kind: 'viewer',
        viewerId: current.viewer.id,
        viewerLogin: current.viewer.login,
        generation: current.generation,
      }

    return cachedAccess
  })
  const guestAvailable = computed(() => access.value.kind === 'guest')
  const emoteGrant = computed<EmoteGrant | undefined>((previous) => {
    const current = status.value

    if (current.kind !== 'signed-in' || !current.viewer.canReadEmotes) return
    if (previous?.viewerId === current.viewer.id && previous.generation === current.generation)
      return previous

    return { viewerId: current.viewer.id, generation: current.generation }
  })
  const screen = computed(() =>
    status.value.kind === 'reauthorization-required' || status.value.kind === 'signed-out'
      ? step.value
      : status.value,
  )

  async function observeAccount() {
    if (!isTauri()) {
      status.value = { kind: 'desktop-only' }
      return
    }

    status.value = { kind: 'checking', generation: 0 }

    const onChange = new Channel<AccountUpdate>((update) => {
      if (
        (update.kind === 'signed-out' || update.kind === 'reauthorization-required') &&
        status.value.kind !== update.kind
      ) {
        step.value = { kind: 'ready' }
        removalError.value = ''
      }

      status.value = update
    })

    try {
      await invoke('observe_account', { onChange })
    } catch {
      status.value = { kind: 'unavailable' }
    }
  }

  onMounted(observeAccount)

  async function signIn(delivery: LinkDelivery) {
    if (
      !['ready', 'error', 'signed-in'].includes(screen.value.kind) ||
      consentPending.value ||
      removing.value
    ) {
      return
    }

    const startingStatus = status.value
    await start(delivery, async (copied) => {
      const update = await requestSignIn(delivery, copied)
      if (status.value === startingStatus) status.value = update
    })
  }

  async function removeAccount() {
    const original = status.value

    if (removing.value || !('viewer' in original) || !original.viewer) {
      return
    }

    removing.value = true
    removalError.value = ''

    try {
      const update = await invoke<AccountUpdate>('remove_account', { viewerId: original.viewer.id })

      if (status.value === original) {
        status.value = update
        step.value = { kind: 'ready' }
      }
    } catch (error) {
      removalError.value =
        typeof error === 'string'
          ? error
          : "Couldn't remove the saved account from this PC. Please try again."
    } finally {
      removing.value = false
    }
  }

  return {
    step,
    consentPending,
    screen,
    guestAvailable,
    browserViewerId,
    access,
    emoteGrant,
    signIn,
    cancelSignIn,
    removeAccount,
    removing,
    removalError,
    observeAccount,
  }
}

export type TwitchAccount = ReturnType<typeof useTwitchAccount>
