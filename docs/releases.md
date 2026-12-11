# Windows releases and updates

Twigchat ships a Windows x64 NSIS installer. The installer has no Windows publisher certificate. Tauri update signatures use a separate free key pair to verify downloaded updates.

## Branches and versions

Use feature branches and pull requests into `develop`, then merge the release pull request from `develop` into `main`. Preserve Conventional Commit messages when merging the integration branch so the release includes each change's version meaning. Pull requests into either branch check the apps they change. A push to `main` runs the Windows checks and publishes only when desktop inputs change.

Protect `main` against force pushes. Tags, asset uploads and draft promotion are separate GitHub operations. The publisher checks reachability before those steps; branch protection prevents history rewrites between checks. Published Windows tags are release records and must not be rewritten.

The first release is `1.0.0`. Afterwards the Windows publisher uses semantic-release's Conventional Commit analyzer and notes generator on desktop-related commits since the last release tag. Website-only, Worker-only and repository-documentation commits do not affect the desktop version or release notes:

| Change | Next version |
| --- | --- |
| `fix:`, documentation, chores and other changes | Patch, such as 1.0.1 |
| `feat:` | Minor, such as 1.1.0 |
| `feat!:`, another breaking header, or a `BREAKING CHANGE:` footer | Major, such as 2.0.0 |

The strongest change wins. Git tags are the release-version record. The `1.0.0` values in the source checkout are the development baseline. Release CI injects the selected version into the desktop package, Cargo package and native lockfile before building. It does not push version-only commits back into either branch. There is no npm publication.

## GitHub workflow

`.github/workflows/checks.yml` compares pull requests against their merge base and runs only the affected apps' checks. Desktop changes run lint/format checks, type checks, release-policy tests, Vue/Rust tests, Edge layout checks and the Windows installer upgrade check. Page changes run page lint and artifact tests. Worker changes run Worker tests. The workflow always reports the change-detection job, and unaffected app jobs are skipped. Workflows use standard GitHub-hosted runners.

`.github/workflows/publish.yml` runs a lightweight detector for every push to `main`. It reads the full local Git diff between the pre-push and pushed commits, without GitHub's native path-filter limits. If a force push leaves the old commit outside the fetched history, the detector fetches that exact object or fails visibly. Only affected apps invoke their reusable publication workflows. Website-only pushes allocate no Windows runner and invoke no Worker deployment. Mixed pushes run each affected app independently. The dispatcher has no shared publication concurrency group, so an unrelated push cannot cancel or displace another app's queued publication.

Each app owns its publication workflow and can be retried manually. Automatic publishing on `main` follows these inputs:

| Publication | Inputs |
| --- | --- |
| Windows release | `apps/desktop/**`, `data/**`, root `scripts/**`, `.cargo/**`, Node/Rust pins, root package and lockfile, pnpm/Turbo configuration, release configuration, desktop checks and release workflows |
| GitHub Pages | `apps/page/**`, Node pin, Pages workflow |
| Kick sign-in Worker | `apps/server/**`, Node pin, Worker workflow |

A push touching multiple apps publishes each affected app. Shared Node pin changes affect all three. The page builds with Node directly and the Worker uses its own pinned Wrangler command, so the pnpm lockfile affects only desktop publishing. Changes confined to repository documentation publish nothing. `scripts/app-changes.mjs` defines the boundaries for the push dispatcher, pull requests and desktop commit filtering. Each app also keeps its own manual workflow, restricted to `main`.

Checks and publishing use the same Node 24 pin in `.nvmrc`. Each app uses a branch-scoped concurrency group with `queue: max`, retaining pending production runs when a manual request arrives and isolating feature-branch requests. After entering its group, each publisher selects the current `main` snapshot. This coalesces delayed jobs onto the newest source instead of rolling production back or losing a newer update. The Windows planner then pins that source for checks and publishing. Pages and the Worker test and publish their selected checkout under their own locks. Pages builds and deploys in one job, with a separate artifact name for each run attempt, so retrying a failed deployment rebuilds current content.

`scripts/publish-windows.mjs` publishes the exact immutable revision that passed the Windows checks. It builds the signed installer, pushes only the version tag, and uploads the release assets. It never pushes the `main` branch or requires the checked snapshot to remain its tip. A website or Worker push during checks or building therefore cannot strand the Windows release. It refreshes `main` before and after building, before uploading and immediately before promoting the draft, and refuses a checked revision removed by a force push. An unpublished tag left on discarded history keeps its version reserved but does not block the replacement: subsequent analysis uses reachable tags and allocates a version above every existing tag. Published divergent histories still fail visibly. Runs already superseded by a newer tagged Windows snapshot skip without replacing its release. Desktop commits marked `[skip release]` or `[release skip]` retain the former CLI behavior: they do not influence version selection. [Publication decision](adr/0005-independent-app-publication.md)

For a failed desktop publication, run **Release Windows app** manually on `main`. The planner checks the latest reachable stable version tag's GitHub publication state before choosing the revision for Windows checks. A missing or draft release selects that tag's source, even if website, Worker or newer desktop commits have advanced `main`. Recovery checks and builds that source, retains the version and draft notes (or regenerates notes from the tagged commits), and retries the upload. Current delivery tooling runs outside the checked-out application source so recovery also supports tags from before this publication workflow. A published version is left alone. Rerunning the failed publishing job also recovers a tag it created before the upload failed. A subsequent automatic release with newer desktop changes can supersede an incomplete earlier version.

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

The monorepo is hosted at [twigchat/twigchat](https://github.com/twigchat/twigchat), with the website at [twigchat.github.io/twigchat](https://twigchat.github.io/twigchat/). The public download link uses the latest GitHub release's stable installer name. The release includes a stable download alias so the page does not need a version-number edit or deployment for each desktop release. Page changes publish automatically on `main`; the Pages workflow also supports manual retries.

## Service limits

Standard GitHub-hosted runners are free for public repositories. GitHub Free currently includes 500 MB of Actions artifact storage and 10 GB of cache per repository. Private repository compute has a monthly allowance; public standard-runner builds do not consume it. Release downloads are separate from temporary Actions artifacts. [GitHub Actions billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions), [release asset limits](https://docs.github.com/en/repositories/releasing-projects-on-github/about-releases#storage-and-bandwidth-quotas)

Tauri signatures do not remove Windows SmartScreen or unknown-publisher prompts. [Tauri updater signatures](https://v2.tauri.app/plugin/updater/#signing-updates)
