# Keep one owner and a stable origin for chat scrolling

Twitch, Kick and whispers share a top-origin timeline with browser scroll anchoring disabled. `ChatTimeline` owns the saved message ID and offset, restores it after Vue updates and row resizes, and follows the newest row only when no reading anchor is saved. The old reverse flex timeline moved its origin whenever rows below the reader changed height. Late emote dimensions, native anchoring and fractional bottom-padding corrections could then shift otherwise unchanged text and metadata by a pixel between paints.

Keep the remaining fractional correction outside normal flow and padding, using relative positioning on the list before rasterization. Its parent clips visual overflow so the correction cannot change the scroll range and cause another clamp. A transform can keep the reported boxes steady while text and artwork still snap between painted pixels. Incoming rows below the reader must leave the scroll origin and existing message geometry unchanged. Avoid writing `scrollTop` when its integer position already suffices, because even a redundant write can stop an ongoing smooth scroll. Returning to live releases the retained reading window and follows the positive maximum scroll offset.

Live following needs the same precision as a saved reading position. After following the integer scroll limit, measure the actual list edge and compensate its fractional gap to the viewport. Resetting that fraction to zero at the live edge leaves a changing gap when mixed-height old rows retire. The original follow test used whole-pixel text rows and missed this case. Protect both states with mixed-emote history and actual paint-frame comparisons after repeated retention rollover.

A scroll event alone does not identify its cause. Window and composer resizes can clamp the positive scroll offset and emit the same event as browser Find or focus navigation. Explicit wheel, navigation-key, touch and scrollbar gestures establish reader intent. Also accept an external scroll when content height and viewport dimensions are unchanged and there is no pending viewport layout change. This lets browser Find, next/previous matches and accessibility focus establish a new reading anchor without detecting a particular shortcut or disabling stability protection. Capture this navigation before Vue patches rows, since the browser's scroll event can still be queued then.

Track viewport style/class mutations and window resize notifications as layout invalidations, settling them on the next frame. Dimensions alone miss a transient resize that returns to the original size before the scroll event. Remembering the corrected position consumes the owner's own style mutations. Search continues to use the browser's interface and only covers retained page content. Selection timing is browser-dependent, so it is not the navigation gate. [HTML Find and selection](https://html.spec.whatwg.org/multipage/interaction.html#find-in-page)

Browser anchoring and reverse flex made following the live edge convenient, but preserving their zero-based live offset is less valuable than keeping history stationary. Reintroducing either requires the strict paint-frame regression and the wheel, smooth-scroll, image-failure, resize, moderation and channel-switch cases to pass together. A final row offset within one CSS pixel is insufficient evidence for this bug.

[Timeline](../../apps/desktop/src/features/chat/ChatTimeline.vue), [Pixel regression](../../apps/desktop/scripts/layout/chat-stability.mjs)

[Live-edge regression](../../apps/desktop/scripts/layout/live-chat-stability.mjs)

[Search regression](../../apps/desktop/scripts/layout/browser-find.mjs)
