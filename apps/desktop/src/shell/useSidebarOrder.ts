import { computed, shallowRef, watch, type ComputedRef } from 'vue'
import type { WhisperThread } from '../features/whispers/useWhispers'

export function useSidebarOrder<T extends { key: string; channel: unknown; live: boolean }>(
  channels: ComputedRef<T[]>,
  whispers: () => WhisperThread[] | undefined,
  accountLogin: () => string | undefined,
  move: (membership: string, target: string, after: boolean) => void,
) {
  const whisperPositions = shallowRef<{ id: string; index: number }[]>([])
  watch(accountLogin, () => {
    whisperPositions.value = []
  })
  type Entry = T | { key: string; peer: WhisperThread }
  const isLive = (entry: Entry) => 'channel' in entry && entry.live
  const preferredEntries = computed(() => {
    const entries: Entry[] = [...channels.value]
    const peers = new Map(
      (whispers() ?? []).map((peer) => [peer.id, { key: 'whisper-' + peer.id, peer }]),
    )
    for (const { id, index } of whisperPositions.value) {
      const entry = peers.get(id)
      if (entry) {
        entries.splice(index, 0, entry)
        peers.delete(id)
      }
    }
    return [...entries, ...peers.values()]
  })
  const chatEntries = computed(() => {
    const entries = preferredEntries.value
    return [...entries.filter(isLive), ...entries.filter((entry) => !isLive(entry))]
  })

  let dragging: string | undefined
  const drop = shallowRef<{ key: string; after: boolean }>()

  function startDrag(event: DragEvent, key: string) {
    if (!event.dataTransfer) return

    dragging = key
    event.dataTransfer.effectAllowed = 'move'
    event.dataTransfer.setData('application/x-twigchat-channel', key)
  }

  function overChannel(event: DragEvent, key: string) {
    drop.value = undefined
    if (!dragging || !event.dataTransfer || !(event.currentTarget instanceof HTMLElement)) return

    const entries = chatEntries.value
    const from = entries.findIndex((entry) => entry.key === dragging)
    const target = entries.findIndex((entry) => entry.key === key)
    if (from < 0 || target < 0 || isLive(entries[from]) !== isLive(entries[target])) return

    event.preventDefault()
    event.dataTransfer.dropEffect = 'move'
    const bounds = event.currentTarget.getBoundingClientRect()
    const after = event.clientY >= bounds.top + bounds.height / 2
    const insertion = target + Number(after)
    if (insertion !== from && insertion !== from + 1) drop.value = { key, after }
  }

  function dropChannel(event: DragEvent, key: string) {
    overChannel(event, key)
    const destination = drop.value
    // Apply the drag to the saved order so stream status changes never rewrite it.
    const ordered = [...preferredEntries.value]
    const from = ordered.findIndex((entry) => entry.key === dragging)
    endDrag()

    if (!destination || from < 0) return

    const [moved] = ordered.splice(from, 1)
    const target = ordered.findIndex((entry) => entry.key === destination.key)

    if (target < 0) return

    ordered.splice(target + Number(destination.after), 0, moved)
    whisperPositions.value = ordered.flatMap((entry, index) =>
      'peer' in entry ? [{ id: entry.peer.id, index }] : [],
    )
    if (!('channel' in moved)) return

    const publicOrder = ordered.filter((entry) => 'channel' in entry)
    const index = publicOrder.indexOf(moved)

    if (channels.value[index]?.key === moved.key) return

    const next = publicOrder[index + 1]
    const neighbor = next ?? publicOrder[index - 1]

    if (neighbor) move(moved.key, neighbor.key, !next)
  }

  function endDrag() {
    dragging = undefined
    drop.value = undefined
  }

  return { chatEntries, drop, startDrag, overChannel, dropChannel, endDrag }
}
