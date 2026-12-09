import { Channel, invoke } from '@tauri-apps/api/core'
import { computed, onMounted, ref, shallowRef } from 'vue'
import { useBrowserSignIn, type LinkDelivery } from './useBrowserSignIn'
import type { ChannelAccess } from './useTwitchAccount'

export interface KickViewer {
  id: string
  login: string
  avatarUrl?: string
}

interface KickAccountStatus {
  configured: boolean
  publicClient: boolean
  directChat: boolean
  clientId: string | null
  selected: KickViewer | null
  saved: KickViewer[]
}

export function useKickAccount(desktop: boolean) {
  const status = shallowRef<KickAccountStatus>()
  const error = ref('')
  const action = ref('')
  const { step, consentPending, start, cancelSignIn } = useBrowserSignIn(() =>
    invoke('cancel_kick_sign_in'),
  )
  let latest = 0

  async function reload() {
    if (!desktop) return
    const request = ++latest
    error.value = ''
    try {
      const current = await invoke<KickAccountStatus>('kick_account_status')
      if (request === latest) status.value = current
    } catch {
      if (request === latest) error.value = "Couldn't load Kick accounts on this PC."
    }
  }
  onMounted(reload)

  async function change(
    command: 'select_kick_account' | 'remove_kick_account',
    viewerId: string | null,
  ) {
    if (action.value || consentPending.value) return
    ++latest
    error.value = ''
    step.value = { kind: 'ready' }
    action.value = command
    try {
      status.value = await invoke<KickAccountStatus>(command, {
        viewerId,
        expectedViewerId: status.value?.selected?.id ?? null,
      })
    } catch (reason) {
      await reload()
      error.value = typeof reason === 'string' ? reason : "Couldn't update your Kick account."
    } finally {
      action.value = ''
    }
  }

  const directoryKey = computed(() => {
    const current = status.value
    if (current?.directChat) return 'direct'
    if (current?.configured && !current.publicClient) return current.clientId ?? undefined
  })

  const access = computed<ChannelAccess>((previous) => {
    const selected = status.value?.selected
    const kind = !directoryKey.value ? 'cached' : selected ? 'viewer' : 'guest'
    if (kind === 'cached')
      return previous?.kind === 'cached' ? previous : { kind, platform: 'kick' }
    if (
      previous?.kind === kind &&
      (previous.kind === 'guest' ||
        (previous.viewerId === selected?.id && previous.viewerLogin === selected?.login))
    )
      return previous
    if (kind === 'viewer' && selected)
      return {
        kind,
        platform: 'kick',
        generation: 0,
        viewerId: selected.id,
        viewerLogin: selected.login,
      }
    return { kind: 'guest', platform: 'kick', generation: 0 }
  })

  return {
    desktop,
    status,
    action,
    step,
    consentPending,
    error,
    directoryKey,
    access,
    reload,
    async signIn(delivery: LinkDelivery) {
      if (
        delivery !== 'clipboard' ||
        !status.value?.configured ||
        action.value ||
        consentPending.value
      )
        return
      ++latest
      error.value = ''
      await start(delivery, async (copied) => {
        try {
          status.value = await invoke<KickAccountStatus>('kick_sign_in', {
            onLinkReady: new Channel<null>(() => copied()),
          })
        } catch (reason) {
          await reload()
          throw reason
        }
      })
    },
    cancelSignIn,
    select: (viewerId: string | null) => change('select_kick_account', viewerId),
    remove: (viewerId: string) => change('remove_kick_account', viewerId),
  }
}

export type KickAccount = ReturnType<typeof useKickAccount>
