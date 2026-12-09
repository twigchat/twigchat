# Keep the signed-in Twitch connection in Rust

Tauri's Rust process owns Twitch credentials, channel lookup, sending, live subscriptions, and reconnects. Keeping those operations together lets the same session renew credentials and recover the connection while the reader stays in place. Vue owns the bounded message history, draft, and scroll position. It sends viewer actions to Rust and receives conversation updates that it can also replay in UI tests.

For multiple joined channels, Rust also owns the saved workspace list. The Twitch session can change while the list and Vue conversations stay in place. Each read or send belongs to the channel membership and session that started it. Vue opens readers for the visible chat and channels with **Keep connection** enabled. Closing a reader preserves its conversation for the session. Leaving and rejoining creates a new membership, even for the same broadcaster.
