# Preparing public source

## Publication boundary

Publish the reviewed source snapshot as a new root commit after cleanup. The original development history contains personal commit-author metadata and older participant references and captures. An ordinary squash into the oldest commit retains that commit's author metadata unless it is explicitly replaced. Use the maintainer's chosen public identity and GitHub no-reply address for both author and committer.

Verify the resulting public commit has no parents, `git rev-list --count HEAD` returns `1`, and `git log --format=fuller -1` shows only the intended public identity. Push the reviewed branch explicitly. Keep prototype branches, tags, backup refs, reflogs and Codex checkpoint refs local. `--all` and `--mirror` can publish old history. Deleting a file from the current tree does not remove its earlier versions.

## Local working material

`.scratch/` is the ignored local Markdown tracker for specs, tickets, decisions and verification records. The skills' instruction to publish to this tracker means creating a local file. It does not mean publishing it to GitHub. Keep existing notes on the maintainer's PC. A fresh clone creates new local notes when needed.

The public [project brief](../PROJECT.md), [Kick integration guide](kick-integration.md), glossary, style guide and architecture records carry the continuing project contract. Public docs must not depend on files under `.scratch/`.

Package stores, build outputs, Wrangler state, environment files, private keys and generated design galleries are also ignored. Inspect staged additions before the initial commit, including anything added with `git add -f`. Credentials must remain in the viewer's credential store, publisher environment, GitHub secrets or Cloudflare secret bindings.

## Identities and artwork

Use invented accounts, small synthetic IDs, locally generated avatars and fictional messages in fixtures and screenshots. `ol_web` and `ol_web2` are permitted maintainer test handles. Required protocol hostnames, public application client IDs, provider emote names and catalogue artwork IDs are integration data. They are separate from captured participant profiles and account credentials.

The public page uses fictional conversations and intentional player artwork. [Capture workflow](../design/README.md) Historical sketches, real stream photos, duplicate design exports and obsolete screenshot galleries are excluded.

Ignored live emote tests require the maintainer to supply `TWIGCHAT_TEST_7TV_VIEWER` (a Twitch ID, or `kick:ID`) or `TWIGCHAT_TEST_EMOTE_BROADCASTER` (a Twitch broadcaster ID). They have no third-party account defaults. Routine Rust, Vue and browser replays use local fixtures.

## Secret scan and final inspection

Run a current Gitleaks scanner locally with redaction, writing reports into ignored `.scratch/public-release/`. Scan the candidate public tree and its final history. Separately scan the original development refs when checking whether any credential requires rotation. Reports may contain author metadata even when secret values are redacted; keep them local.

```powershell
gitleaks git . --log-opts=--all --redact=100 --report-format json --report-path .scratch/public-release/history.json
git diff --cached --stat
git ls-files .scratch .pnpm-store
```

The last command must produce no paths. The current Twitch public client ID in `.cargo/config.toml` is intentionally included in desktop binaries and can trigger Gitleaks' Twitch token rule. Review that exact finding as a public registration identifier; do not suppress the whole token rule. Kick's public client ID and Worker origin are also intentional desktop configuration. Cloudflare account IDs and API tokens belong in publisher environment configuration. A public client ID does not authorize requests as a viewer.

Before publishing, review all remaining binary files visually, check text fixtures for account details and private message captures, verify documentation links, and run the project's checks. A secret scan does not identify every personal reference or image. If a real credential is found, remove it from the candidate and rotate it before publication.
