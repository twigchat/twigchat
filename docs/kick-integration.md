# Kick integration

Twitch and Kick share the desktop workspace, timeline, composer, filters, account controls and local settings. Each platform has separate accounts and channel identities. The desktop connects directly to each platform for chat. A stateless publisher-operated Worker exchanges and refreshes Kick viewer tokens.

## Capabilities

| Area | Kick behavior |
| --- | --- |
| Discovery | Exact channel lookup and matching saved channels. Twitch-wide partial-name search has no equivalent here. |
| Reading | Direct guest connection, with recent-message polling when the socket is unsupported. Public history loads on join when available. |
| Sending | The selected Kick viewer sends messages and replies through Kick's API with `chat:write`. |
| Accounts | Copy a sign-in link into a browser on the same PC. Switch saved viewers, sign out, or remove a viewer. Twitch's phone/device approval is separate. |
| Emotes | Received Kick emotes retain their artwork. The picker includes Kick Global and Emoji sets, bundled fallback names and IDs, and 7TV artwork. Native sending depends on Kick's eligibility rules. |
| Profiles | Reuse available photos as a guest and fetch photos in batches while signed in. Twitch archive and whisper features have different coverage. |
| Background reading | Keep connection uses the shared workspace controls and request budget. Polling can delay mentions and miss individual deletions or messages during heavy bursts. |

## Direct desktop access

The build reads `TWIGCHAT_KICK_DIRECT_CHANNELS_URL` and `TWIGCHAT_KICK_DIRECT_REALTIME_URL` from Cargo configuration. When Kick reports an unsupported socket, the visible reader checks recent messages about every four seconds. Background readers with Keep connection check about every 30 seconds. Selecting one refreshes it as soon as the shared budget allows. Reader replacements share a four-second history cooldown.

Local Rust and Vue replays cover the directory, event transport, accounts and shared chat behavior without real participant data.

## Sign-in and credentials

The publisher registers Twigchat with callback `http://localhost:3001/kick/callback`, permissions `user:read` and `chat:write`, and webhooks disabled. Viewers authorize their own account in a browser on the same PC. Registration and developer secrets are publisher concerns, outside the viewer's account flow.

The desktop sends the authorization code and PKCE verifier to the Worker over HTTPS. Refresh tokens also pass through it in memory. The Worker adds its encrypted `KICK_CLIENT_SECRET` binding and returns Kick's token response. Request logging is disabled. The desktop saves refresh tokens in Windows Credential Manager. Existing personal registrations retain the grants issued by their own app. [Worker setup](../apps/server/README.md)

The client IDs and Worker URL in Cargo configuration are public desktop configuration. Cloudflare account configuration and credentials are supplied through the publisher's environment and secret bindings.

Consult Kick's published [OAuth documentation](https://docs.kick.com/getting-started/generating-tokens-oauth2-flow) and [API documentation](https://docs.kick.com/) when changing platform requests. Windows publishing is described in the [release guide](releases.md).
