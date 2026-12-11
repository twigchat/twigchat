# Twigchat landing page

This is a standalone static page. It owns its HTML, CSS, screenshots, Okayeg artwork, Inter fonts, and font license. It does not import desktop or server code, install dependencies, or run client-side JavaScript.

## Preview and build

Use Node 24. From the repository root:

```powershell
pnpm page
pnpm build:page
pnpm --filter @twigchat/page test
pnpm --filter @twigchat/page lint
```

The preview builds the page and serves it at `http://127.0.0.1:4174/`. Restart it after editing to rebuild. Set `PORT` to choose another port.

The page also works without pnpm or the rest of the monorepo. From this folder:

```powershell
node scripts/preview.mjs
node scripts/build.mjs
node --test scripts/build.test.mjs
```

The build produces `dist/`. Only the rendered HTML, styles, and files from `public/` enter that directory. The test checks the exact artifact contents to catch accidental additions. Lint uses the monorepo's existing Oxlint and Oxfmt tools.

## Content and assets

- `src/index.html` contains the selectable page copy and semantic structure.
- `src/page.css` owns layout and responsive behavior.
- `src/tokens.css` contains local copies of the desktop palette and button tokens. Changes to desktop styling do not silently change this page.
- `public/assets/` contains the copied screenshots, artwork, and fonts. The history preview uses an SVG viewBox to display exactly the specified `(1, 172)` to `(400, 449)` excerpt of its original capture.
- `public/licenses/Inter-OFL.txt` accompanies the bundled Inter fonts.
- `site.config.json` holds the Windows installer URL.

The public screenshots show fictional accounts and conversations, with intentional player artwork in the hero. The [capture workflow](../../design/README.md) records how to regenerate the hero. The account image includes both Twitch and Kick. Refer to the [project brief](../../PROJECT.md) and [Kick integration guide](../../docs/kick-integration.md) for platform qualifications.

## Windows download

`windowsInstallerUrl` points to `https://github.com/twigchat/twigchat/releases/latest/download/Twigchat-setup.exe`. Each Windows release supplies that stable installer alias. The link becomes available when the first release is published.

The release alias keeps the page current without editing a version number. The action becomes a normal link. The build rejects non-HTTPS URLs and URLs containing credentials. No browser script or network request is needed to discover a release.

## GitHub Pages

This monorepo lives at [twigchat/twigchat](https://github.com/twigchat/twigchat). Its website is published at [twigchat.github.io/twigchat](https://twigchat.github.io/twigchat/). Resource URLs are relative so the page works under the project path.

The [push dispatcher](../../.github/workflows/publish.yml) selects the [Pages workflow](../../.github/workflows/page.yml) when the complete pushed Git diff changes `apps/page`, the Node pin or the Pages workflow on `main`. The Pages workflow also supports manual retries (`workflow_dispatch`) from `main`. It uses Node directly, checks the artifact, and uploads only `apps/page/dist`. Desktop and Worker changes do not redeploy the page. Pull requests run page lint and artifact tests when page inputs change.

Complete the [public source checks](../../docs/public-release.md) before publishing the initial source. To publish the website:

1. In the repository's Settings, Pages, select **GitHub Actions** as the build and deployment source.
2. Push page changes to `main`, or run **Twigchat landing page** from the Actions tab with `main` selected. Its `github-pages` environment reports the resulting URL.

The Windows installer link becomes available when the first app release is published. The website keeps using the latest release through its stable installer URL.
