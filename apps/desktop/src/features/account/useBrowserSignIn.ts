import { computed, shallowRef } from 'vue'

export type LinkDelivery = 'qr' | 'clipboard'
export type DevicePrompt = { verificationUri: string; userCode: string }
export type SignInStep =
  | { kind: 'ready' }
  | { kind: 'waiting'; notice: string; device?: DevicePrompt }
  | { kind: 'cancelling' }
  | { kind: 'error'; message: string; delivery: LinkDelivery }

export function useBrowserSignIn(cancelRequest: () => Promise<unknown>) {
  const step = shallowRef<SignInStep>({ kind: 'ready' })
  const consentPending = computed(
    () => step.value.kind === 'waiting' || step.value.kind === 'cancelling',
  )
  const cancelling = computed(() => step.value.kind === 'cancelling')
  let latest = 0

  async function start(
    delivery: LinkDelivery,
    request: (ready: (device?: DevicePrompt) => void) => Promise<void>,
  ) {
    if (consentPending.value) return
    const id = ++latest
    const attempt = {
      kind: 'waiting',
      notice: delivery === 'clipboard' ? 'Copying sign-in link…' : 'Getting your Twitch QR code…',
    } as const
    step.value = attempt
    try {
      await request((device) => {
        if (step.value === attempt) {
          step.value = {
            kind: 'waiting',
            notice: device
              ? 'Scan with your phone to sign in to Twitch.'
              : 'Link copied. Paste it into your preferred browser on this PC to sign in.',
            device,
          }
        }
      })
      if (id === latest) step.value = { kind: 'ready' }
    } catch (error) {
      if (id !== latest) return
      step.value = cancelling.value
        ? { kind: 'ready' }
        : {
            kind: 'error',
            delivery,
            message:
              typeof error === 'string' ? error : "Couldn't start sign-in. Please try again.",
          }
    }
  }

  async function cancelSignIn() {
    if (step.value.kind !== 'waiting') return
    const request = { kind: 'cancelling' } as const
    step.value = request
    try {
      await cancelRequest()
    } catch {
      if (step.value === request) {
        step.value = { kind: 'waiting', notice: "Couldn't cancel sign-in. Please try again." }
      }
    }
  }

  return { step, consentPending, start, cancelSignIn }
}
