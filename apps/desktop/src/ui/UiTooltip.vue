<template>
  <Teleport to="body">
    <TooltipCard
      v-if="label"
      id="twigchat-tooltip"
      ref="card"
      :label="label"
      :artwork="artwork"
      :thumbnail="thumbnail"
      :style="{ left: x + 'px', top: y + 'px' }"
      @resize="place"
      @thumbnail-error="
        thumbnail = '';
        nextTick(place)
      "
    />
  </Teleport>
</template>

<script setup lang="ts">
import { nextTick, onMounted, onUnmounted, ref, useTemplateRef } from 'vue'
import TooltipCard, { type TooltipArtwork } from './TooltipCard.vue'
import { isTauri } from '@tauri-apps/api/core'
import { useSidebarTooltip } from './sidebarTooltip'

const label = ref('')
const artwork = ref<TooltipArtwork[]>([])
const thumbnail = ref('')
const x = ref(0)
const y = ref(0)
const card = useTemplateRef('card')
let anchor: HTMLElement | undefined
let chatHover: { surface: Element; rect: DOMRect } | undefined
let pointer: { x: number; y: number } | undefined
let keyboardFocus = true
const previewGroup = '[data-tooltip-stack], [data-emote-preview-group]'
let durationTimer: number | undefined
const setNativeTooltip = useSidebarTooltip()
const listeners = new AbortController()
const chatResize = typeof ResizeObserver === 'undefined' ? undefined : new ResizeObserver(place)
const changes = new MutationObserver((records) => {
  if (chatHover) {
    if (!chatHover.surface.isConnected || chatHover.surface.closest('[data-tooltip-suspended]'))
      close()
  } else if (!anchor?.isConnected || target(anchor) !== anchor) close()
  else if (records.some((record) => record.type === 'attributes' || record.target === anchor))
    show(anchor)
})

function place() {
  const popup = card.value?.element
  if (!anchor || !popup) return

  const rect = chatHover?.rect ?? anchor.getBoundingClientRect()
  const gap = 6
  const rail = anchor.closest('.rail')
  const watching = document.querySelector<HTMLElement>('.workspace.watching')
  const native = !!(rail && watching && isTauri())
  // Keep other controls' DOM tooltips clear of the video. A sidebar tooltip
  // gets its own click-through surface above both the player and saved websites.
  const chat = !rail
    ? watching?.querySelector(':scope > .region')?.getBoundingClientRect()
    : undefined
  popup.style.visibility = native ? 'hidden' : ''
  const availableWidth = rail ? innerWidth - rect.right : (chat?.width ?? innerWidth)
  popup.style.maxInlineSize = `min(20rem, ${availableWidth - 2 * gap}px)`
  popup.style.maxBlockSize = chat ? `${chat.height - 2 * gap}px` : ''
  const box = popup.getBoundingClientRect()
  const left = rail ? rect.right + gap : rect.left
  const top = rail
    ? rect.top
    : rect.bottom + gap + box.height <= innerHeight
      ? rect.bottom + gap
      : rect.top - box.height - gap
  x.value = Math.max((chat?.left ?? 0) + gap, Math.min(left, innerWidth - box.width - gap))
  y.value = Math.max((chat?.top ?? 0) + gap, Math.min(top, innerHeight - box.height - gap))
  const scale = window.devicePixelRatio
  void setNativeTooltip(
    native
      ? {
          label: label.value,
          thumbnail: thumbnail.value,
          x: Math.round(x.value * scale),
          y: Math.round(y.value * scale),
          width: Math.ceil(box.width * scale),
          height: Math.ceil(box.height * scale),
        }
      : null,
  )
}

function detach() {
  window.clearTimeout(durationTimer)
  changes.disconnect()
  chatResize?.disconnect()
  if (anchor) {
    const ids = (anchor.getAttribute('aria-describedby') ?? '')
      .split(' ')
      .filter((id) => id && id !== 'twigchat-tooltip')
    if (ids.length) anchor.setAttribute('aria-describedby', ids.join(' '))
    else anchor.removeAttribute('aria-describedby')
  }
  anchor = undefined
  chatHover = undefined
}

function close() {
  detach()
  void setNativeTooltip(null)
  label.value = ''
  thumbnail.value = ''
  artwork.value = []
}

function show(el: HTMLElement, surface?: Element) {
  if (el !== anchor) {
    detach()
    anchor = el
    if (surface) chatHover = { surface, rect: el.getBoundingClientRect() }
    const chat = document.querySelector('.workspace > .region')
    if (chat) chatResize?.observe(chat)
    el.setAttribute(
      'aria-describedby',
      [el.getAttribute('aria-describedby'), 'twigchat-tooltip'].filter(Boolean).join(' '),
    )
    changes.observe(el, {
      childList: el.matches(previewGroup),
      attributes: true,
      attributeFilter: [
        'data-tooltip',
        'data-tooltip-image',
        'data-tooltip-started-at',
        'data-emote-preview',
        'data-avatar-preview',
      ],
    })
    for (
      let parent = el.parentElement;
      parent && parent !== document.body;
      parent = parent.parentElement
    ) {
      changes.observe(parent, {
        childList: true,
        attributes: true,
        attributeFilter: parent.matches('.workspace')
          ? ['class', 'data-view', 'data-tooltip-suspended']
          : ['data-tooltip-suspended'],
      })
    }
  }
  label.value = el.dataset.tooltip ?? ''
  window.clearTimeout(durationTimer)
  if (el.dataset.tooltipStartedAt) {
    const elapsed = Date.now() - Date.parse(el.dataset.tooltipStartedAt)
    if (Number.isFinite(elapsed) && elapsed >= 0) {
      const minutes = Math.floor(elapsed / 60_000)
      const hours = Math.floor(minutes / 60)
      label.value += '\nLive for ' + (hours ? hours + 'h ' : '') + (minutes % 60) + 'm'
      durationTimer = window.setTimeout(() => show(el), 60_000 - (elapsed % 60_000))
    }
  }
  const images =
    el instanceof HTMLImageElement
      ? [el]
      : el.matches(previewGroup)
        ? Array.from(el.querySelectorAll<HTMLImageElement>('img[data-emote-preview]'))
        : []
  const avatar = el.dataset.avatarPreview
  artwork.value = avatar
    ? [{ src: avatar, fallback: el.querySelector('img')?.src || avatar, avatar: true }]
    : images
        .filter((img) => img.dataset.emotePreview)
        .map((img) => ({ src: img.dataset.emotePreview!, fallback: img.currentSrc || img.src }))
  const src = el.dataset.tooltipImage
  thumbnail.value =
    src &&
    (/^https:\/\/(static-cdn\.jtvnw\.net|images\.kick\.com|files\.kick\.com)\//.test(src) ||
      /^https:\/\/web\.kick\.com\/api\/v1\/channels\/\d+\/thumbnail\.jpeg(?:\?|$)/.test(src))
      ? src.replace('{width}', '320').replace('{height}', '180')
      : ''
  void nextTick(place)
}

function target(node: EventTarget | null) {
  if (!(node instanceof Element) || node.closest('[data-tooltip-suspended]')) return null
  const el = node.closest<HTMLElement>(previewGroup) ?? node.closest<HTMLElement>('[data-tooltip]')
  return el?.dataset.tooltip ? el : null
}

function scrollingChat(node: EventTarget | null) {
  return node instanceof Element ? node.closest('[data-stable-hover]') : null
}

function move(event: PointerEvent) {
  if (pointer?.x === event.clientX && pointer.y === event.clientY) return

  pointer = { x: event.clientX, y: event.clientY }
  const surface = scrollingChat(event.target)
  if (!surface && !chatHover) return

  keyboardFocus = false
  const el = target(event.target)
  if (el === anchor) return
  if (el) show(el, surface ?? undefined)
  else close()
}

function enter(event: PointerEvent | FocusEvent) {
  if (event.type === 'focusin' && !keyboardFocus) return
  const el = target(event.target)
  if (event.type === 'pointerover') {
    if (chatHover || scrollingChat(event.target)) return
    if (el === target(event.relatedTarget)) return
    keyboardFocus = false
  }
  if (el === anchor) return
  if (el) show(el)
  else close()
}

function leave(event: PointerEvent | FocusEvent) {
  if (event.type === 'focusout' && !keyboardFocus) return
  if (event.type === 'pointerout' && (chatHover || scrollingChat(event.target))) return
  // A move directly to another trigger is handled by its enter event. Keep
  // the existing card mounted between them, including its native window.
  if (anchor && target(event.target) === anchor && !target(event.relatedTarget)) close()
}

function onScroll(event: Event) {
  if (chatHover || !anchor || !(event.target instanceof Node) || !event.target.contains(anchor))
    return

  if (anchor.matches(':hover, :focus-within')) place()
  else close()
}

function onWindowBlur() {
  const hovered = anchor
  if (!hovered) return
  // Edge also blurs the parent window when the Twitch iframe receives focus.
  // Wait for that transfer before deciding whether the viewer left the app.
  window.setTimeout(() => {
    if (anchor !== hovered) return
    const playerHasFocus = document.activeElement?.matches('.stream-pane iframe')
    if (document.hasFocus() && playerHasFocus && hovered.matches(':hover')) return
    close()
  }, 0)
}

onMounted(() => {
  const options = { signal: listeners.signal }
  document.addEventListener('pointerover', enter, options)
  document.addEventListener('pointerout', leave, options)
  document.addEventListener('pointermove', move, options)
  document.documentElement.addEventListener(
    'pointerleave',
    () => {
      pointer = undefined
      if (chatHover) close()
    },
    options,
  )
  document.addEventListener('focusin', enter, options)
  document.addEventListener('focusout', leave, options)
  document.addEventListener(
    'pointerdown',
    (event) => {
      keyboardFocus = false
      if (event.button === 0 && anchor?.closest('.rail') && target(event.target) === anchor) return
      close()
    },
    options,
  )
  document.addEventListener('contextmenu', close, { ...options, capture: true })
  document.addEventListener(
    'keydown',
    (event) => {
      const dismiss =
        event.key === 'Escape' ||
        event.key === 'ContextMenu' ||
        (event.shiftKey && event.key === 'F10')
      keyboardFocus = !dismiss
      if (dismiss) close()
    },
    { ...options, capture: true },
  )
  document.addEventListener('scroll', onScroll, { ...options, capture: true })
  document.addEventListener(
    'wheel',
    (event) => {
      if (chatHover && scrollingChat(event.target) === chatHover.surface) close()
    },
    { ...options, passive: true },
  )
  window.addEventListener('resize', place, options)
  window.addEventListener('blur', onWindowBlur, options)
})

onUnmounted(() => {
  listeners.abort()
  close()
})
</script>
