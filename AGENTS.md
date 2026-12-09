# Working on Twigchat

Twigchat is a unified desktop interface for Twitch and Kick. For user-facing features and fixes, check both platforms and share the workflow and implementation wherever their capabilities allow. Verify the behavior for each supported platform and explain any platform-specific limitations in the handoff.

Before planning a feature, choosing a dependency, or changing user-visible behavior, read the relevant section of [the project brief](PROJECT.md). For Kick discovery, accounts, chat and feature differences, consult the [Kick integration guide](docs/kick-integration.md). Keep Twigchat services on the viewer's computer, apart from the documented stateless Kick sign-in Worker.

For desktop UI, use the [shared components and design tokens](docs/desktop-style-guide.md#extending-the-design-system). If a visual role is missing, add it to the design system before using it in a feature, even for its first use. For the default message filter, edit the [JSON word list](data/weeb-filter.json).

Prefer unattended Rust and Vue tests and the Windows build for routine verification. For live Twitch consent, let the viewer use their own browser. [Verification commands](docs/agents/development.md#verify-and-build)

Ship Windows x64 builds only. Use `develop` for integration and `main` for published releases. Use Conventional Commit titles so release automation can choose the next version. For release builds, updater keys and GitHub publishing, follow the [release guide](docs/releases.md).

Release readiness is determined by the automated Windows checks and release pipeline.

After verifying a desktop change on this PC, [update the installed Windows app](docs/agents/development.md#update-the-installed-windows-app) before handing it back to the viewer.

Use straight apostrophes (U+0027) in replies, documentation, and app text. Keep the same text free of middle dots (U+00B7) and em dashes (U+2014). Use commas, parentheses, lists, or separate sentences where they fit.

Ask the viewer questions in a regular chat message they can answer later.

## Agent skills

- Track specs, issues, and Wayfinder decisions in ignored local Markdown under `.scratch/`. Keep lasting product behavior in `PROJECT.md` and architecture decisions in `docs/adr/`. Follow the [issue tracker conventions](docs/agents/issue-tracker.md).
- Use the [triage labels](docs/agents/triage-labels.md) when assigning work or asking for more information on an implementation issue.
- Consult the [domain documentation conventions](docs/agents/domain.md) when using project terms or making architecture decisions.
