# Development and verification

Run these commands from the repository root. For release builds, signing and versioning, follow the [release guide](../releases.md).

## Run on Windows

Install Node 24, pnpm 10, Rust with the MSVC toolchain, Visual Studio C++ Build Tools with a Windows SDK, and Microsoft Edge WebView2. Rustup uses the repository's pinned compiler. [Tauri Windows prerequisites](https://v2.tauri.app/start/prerequisites/#windows)

```powershell
pnpm install --frozen-lockfile
pnpm desktop
```

For the browser preview, run `pnpm --filter @twigchat/desktop dev`. It uses sample channels and local drafts.

## Verify and build

Use fictional chatters, invented messages and generated artwork in test fixtures, screenshots and documentation. Record live verification results as observations or counts. Omit participant handles, account IDs and profile-image URLs.

The [desktop style guide](../../docs/desktop-style-guide.md) covers visual references, shared controls and code conventions. Run `pnpm lint:fix` for Oxlint fixes and Oxfmt formatting.

Routine verification runs unattended. Rust tests exercise the OAuth callback, isolated Windows credentials, and recorded Helix and EventSub exchanges over loopback. Vue tests exercise account and channel navigation, scrolling, drafts, send outcomes and moderation. Rust and Vue replay the same conversation fixture.

```powershell
pnpm type-check
pnpm lint
pnpm test
pnpm build:windows
```

On Windows, run `pnpm --filter @twigchat/desktop test:layout` to check the two-chat walkthrough in headless Microsoft Edge. It uses local chat traffic and measures the reading position in the rendered app at 500 × 1000 and 360 × 420. The stream walkthrough also checks the portrait startup layout, double-click playback and the player's full bounds in wide and stacked layouts.

Run browser interaction workflows once at the compact window size. Repeat window sizes for responsive layout, wrapping, overflow and scrolling checks. Keep fast behavior tests for account isolation, sends, moderation and provider differences. Avoid browser tests that only assert fixed colors, labels or the presence of controls already used by a workflow.

For recurring pixel jitter while reading older messages, run `pnpm --filter @twigchat/desktop exec node --test --test-name-pattern="stationary message parts" scripts/layout/chat-layout.mjs`. It compares raw paint frames and the body, sender, timestamp and avatar positions during mixed-emote traffic, including emotes without dimensions and both message layouts on both platforms. Each runs with queued delivery at 125% font size and 1.25x display scale, and immediate delivery in the compact viewport at 110% and 1.5x. It is also included in `test:layout`. [Scrolling contract and cause](../../docs/adr/0002-stable-chat-scroll-origin.md)

For jitter while following the newest messages, use the same command with `--test-name-pattern="identical newest message parts"`. It delivers 3,000 mixed-emote messages before checking identical newest rows through further retention rollover. Metadata pixels and the body, sender, timestamp and avatar geometry must stay steady. Run both patterns when changing scrolling, row sizing or retention.

The browser's Find command (Ctrl+F on Windows) searches retained page content. Finding an older message keeps that reading position as new messages arrive. **Jump to latest** resumes live following. Use `--test-name-pattern="browser Find keeps"` with the layout command above to check search selection, next/previous results, incoming traffic and focus navigation on both platforms and layouts.

Run `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml media_commands_do_not_pause_playback -- --ignored --nocapture` on Windows to check media-control isolation with the installed WebView2 runtime. It plays local fixtures in hidden windows using Twitch and Kick browser profiles, both saved and guest, as websites and cross-origin player frames. It verifies autoplay and the player's own mute, pause and play controls without controlling another app's media session.

On x64 Windows, `pnpm build:windows` produces `Twigchat_<version>_x64-setup.exe` under `apps/desktop/src-tauri/target/release/bundle/nsis/`. Run setup to install Twigchat for the current Windows user. Run a newer installer to upgrade in place. Joined channels and settings stay in the viewer's app data directory. The standalone executable is also available at `apps/desktop/src-tauri/target/release/twigchat.exe`.

The Windows pull-request job builds an older test installer and the current version, launches the installed app, and checks the same saved chat in the sidebar before and after the upgrade. It uses an isolated workspace and WebView2 profile. [Installer check](../../apps/desktop/scripts/windows/verify-installer.ps1)

## Update the installed Windows app

Run `pnpm install:windows` from the repository root to deliver a desktop change on this PC. It builds the current checkout and runs its per-user installer, including for same-version rebuilds. If the installed app is open, the command closes it normally just before setup and reopens it afterwards. Closing a chat session discards unsent drafts.

The command checks the installed executable and the Windows registration, then removes older Twigchat x64 installers from the local bundle directory. The current installer stays available there.

## Twitch application

Windows builds include the client ID for `twigchat-app`. Its registered OAuth redirect is `http://localhost:3000/`. Rust listens on loopback during copy-link sign-in. QR sign-in uses Twitch's Device Code Grant. Both sign-in buttons request `user:read:chat`, `user:write:chat`, `user:read:emotes`, `user:manage:whispers` and `user:manage:chat_color`. Existing sign-ins keep their previously granted features. To grant a new permission, open **Account → Twitch accounts**, choose **Copy sign-in link** or **QR sign-in**, and authorize the same viewer again. [Twitch PKCE flow](https://dev.twitch.tv/docs/authentication/getting-tokens-oauth/#pkce-enhanced-authorization-code-grant-flow), [Get User Emotes](https://dev.twitch.tv/docs/api/reference/#get-user-emotes)

To use a different Public Twitch application, register the same redirect and set the environment variable before building or launching. A runtime value overrides the ID included in the build. [Twitch app registration](https://dev.twitch.tv/docs/authentication/register-app/)

```powershell
$env:TWIGCHAT_TWITCH_CLIENT_ID = 'your-public-client-id'
pnpm desktop
```

For the Kick publisher service, see [Worker setup](../../apps/server/README.md) and the [Kick integration guide](../../docs/kick-integration.md). Credentials stay outside version control.

## Project references

- [Desktop style guide](../../docs/desktop-style-guide.md)
- [Project brief](../../PROJECT.md)
- [Windows releases and automatic updates](../../docs/releases.md)
