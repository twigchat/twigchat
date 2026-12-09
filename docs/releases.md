# Windows releases and updates

Twigchat ships a Windows x64 NSIS installer. The installer has no Windows publisher certificate. Tauri update signatures use a separate free key pair to verify downloaded updates.

## Branches and versions

Use feature branches and pull requests into `develop`, then merge the release pull request from `develop` into `main`. Preserve Conventional Commit messages when merging the integration branch so the release includes each change's version meaning. Pull requests into either branch run the Windows checks. Each push to `main` runs those checks again before publishing.

The first release is `1.0.0`. Afterwards semantic-release reads changes since the last release tag:

| Change | Next version |
| --- | --- |
| `fix:`, documentation, chores and other changes | Patch, such as 1.0.1 |
| `feat:` | Minor, such as 1.1.0 |
| `feat!:`, another breaking header, or a `BREAKING CHANGE:` footer | Major, such as 2.0.0 |

The strongest change wins. Git tags are the release-version record. The `1.0.0` values in the source checkout are the development baseline. Release CI injects the selected version into the desktop package, Cargo package and native lockfile before building. It does not push version-only commits back into either branch. There is no npm publication.

## GitHub workflow

`.github/workflows/checks.yml` runs lint/format checks, type checks, release-policy tests, Vue/Rust/Worker/page tests, Edge layout checks and the Windows installer upgrade check. `.github/workflows/release.yml` reuses it on `main`, then builds the signed release installer. Workflows use standard GitHub-hosted runners.

Checks and publishing use the same Node 24 pin in `.nvmrc`. The release tool is pinned to a compatible version, and release-policy tests start its CLI on that runtime.

The release is tagged `v<version>` and includes:

- `Twigchat_<version>_x64-setup.exe`
- Its `.exe.sig` updater signature
- `latest.json`, containing the version, Windows download URL and signature

Assets are uploaded to a draft before it becomes the latest public release. The generated `GITHUB_TOKEN` supplies repository write access for tags and releases. The workflow does not post issue or pull-request comments. Releases are serialized so builds cannot overwrite each other's latest metadata.

Public GitHub releases must be accessible without a token for the app's updater. Repository source and release workflows are kept local until the maintainer pushes them. Make the repository public when publishing it for viewers.

## Signing key

Repository Actions secrets:

- `TAURI_SIGNING_PRIVATE_KEY`
- `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`
- `CLOUDFLARE_ACCOUNT_ID` and `CLOUDFLARE_API_TOKEN` for the separate Kick Worker workflow

The updater public key is bundled in `tauri.conf.json`. Back up the private key and password together outside version control. The local setup keeps them under ignored `.scratch/windows-delivery/signing/`. They are never printed in workflow logs or committed. Viewers need no key or certificate.

The normal `pnpm build:windows` and `pnpm install:windows` commands build a local installer without producing updater signatures. Only release builds use `tauri.release.conf.json` and the publisher's private key. This lets contributors build locally without publisher credentials.

## App behavior

The Windows app checks GitHub Releases after startup and then about every four hours while no update is ready. It downloads an available update automatically. Network or download failures leave chat running and retry later. Once downloaded, **Restart to update** appears in the title bar. Choosing it runs the installer and reopens the app. A failed installation leaves the action available for retry.

Updates preserve the app identifier, saved channels, settings and account storage. Restarting ends the current chat session and clears unsent drafts. The reader chooses when to restart. Both Twitch and Kick use the same updater because the installed Windows app is updated as one package.

## Website

The monorepo is hosted at [twigchat/twigchat](https://github.com/twigchat/twigchat), with the website at [twigchat.github.io/twigchat](https://twigchat.github.io/twigchat/). The public download link uses the latest GitHub release's stable installer name. The release includes a stable download alias so the page does not need a version-number edit for each release. Publish the standalone page with its manual Pages workflow.

## Service limits

Standard GitHub-hosted runners are free for public repositories. GitHub Free currently includes 500 MB of Actions artifact storage and 10 GB of cache per repository. Private repository compute has a monthly allowance; public standard-runner builds do not consume it. Release downloads are separate from temporary Actions artifacts. [GitHub Actions billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions), [release asset limits](https://docs.github.com/en/repositories/releasing-projects-on-github/about-releases#storage-and-bandwidth-quotas)

Tauri signatures do not remove Windows SmartScreen or unknown-publisher prompts. [Tauri updater signatures](https://v2.tauri.app/plugin/updater/#signing-updates)
