# Kick sign-in Worker

The Windows app copies a Kick authorization link for a browser on the same PC. After Kick returns the viewer to Twigchat, the app sends its authorization code and PKCE verifier to this Worker. On later sign-ins it can send a refresh token. The Worker adds the publisher secret and returns Kick's response over HTTPS. Both kinds of token pass through the Worker in memory. Twigchat stores refresh tokens in Windows Credential Manager. Chat traffic goes directly between the viewer and Kick.

## Publisher setup

1. Register the desktop callback `http://localhost:3001/kick/callback` with Kick and enable `user:read` and `chat:write`. Leave webhooks off. Use the same public client ID in Wrangler and the desktop Cargo configuration.
2. Select your Cloudflare account through Wrangler login or set `CLOUDFLARE_ACCOUNT_ID` in your local environment. Deploy from this directory using `npx --yes --package=wrangler@4.170.0 wrangler deploy`. For manual authentication, `npx --yes --package=wrangler@4.170.0 wrangler login --device --browser=false` prints a link and code. Account-specific configuration stays outside the repository.
3. In the Cloudflare dashboard, select **Workers & Pages → twigchat-kick-auth → Settings → Variables and Secrets → Add**. Choose **Secret**, name it `KICK_CLIENT_SECRET`, enter the Kick app's client secret and deploy the change. Use this same field when rotating the secret.
4. The Windows build reads the Worker's HTTPS origin from `TWIGCHAT_KICK_AUTH_URL` at compile time. Keep that setting pointed at the publisher's deployment. The existing personal-registration flow exchanges grants directly with Kick.
5. To enable deployment from GitHub, add repository Actions secrets named `CLOUDFLARE_ACCOUNT_ID` and `CLOUDFLARE_API_TOKEN`, with the token scoped to Workers Scripts Edit on that account. The deployment workflow tests the Worker before deploying changes from `main`. Keep the Kick secret in Cloudflare.

## Verification

Run `node --test worker.test.js`. For a live check, send an empty form by POST to `/token`. HTTP 400 indicates the route and secret binding are present. A real desktop sign-in and refresh verify the secret's value. The Worker disables request logging, rejects extra fields and grants, permits the registered callback, and checks for the two viewer permissions before releasing credentials. A per-IP rate limit allows 30 requests per minute at each Cloudflare location.
