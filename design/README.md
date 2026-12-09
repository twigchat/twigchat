# Desktop design references

The running interface, shared components and [desktop style guide](../docs/desktop-style-guide.md) define the current design. Historical sketches, mockups and duplicate exports are not release assets.

Run `pnpm --filter @twigchat/desktop screenshots:design` from the repository root to generate a local gallery under `.scratch/design/screenshots/`. It uses headless Edge, an isolated profile, a fixed UTC clock, fictional conversations and locally generated artwork. Network routes are fulfilled by the replay. The gallery is ignored working material and can be regenerated when needed.

The four screenshots used by the public page live in `apps/page/public/assets/`. They show fictional viewers, messages and account IDs alongside the chosen player artwork. The chosen player artwork is intentional. Preserve it when refreshing the UI captures. Keep public assets free of live conversations, profile photos and third-party stream captures.
