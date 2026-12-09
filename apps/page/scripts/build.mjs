import { copyFile, cp, mkdir, readFile, rm, writeFile } from "node:fs/promises";

const root = new URL("../", import.meta.url);
const output = new URL("dist/", root);
const downloadIcon = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3v12m-5-5 5 5 5-5M4 15v6h16v-6" /></svg>`;

export function renderDownload(installerUrl) {
  const label = `${downloadIcon} Download for Windows`;

  if (installerUrl === null) {
    return `<button class="download-button" type="button" disabled aria-describedby="download-status">${label}</button>
          <p id="download-status" class="download-status">Windows download isn't available yet.</p>`;
  }

  const url = new URL(installerUrl);

  if (
    typeof installerUrl !== "string" ||
    url.protocol !== "https:" ||
    url.username ||
    url.password
  ) {
    throw new Error("windowsInstallerUrl must be a public HTTPS URL, or null before release.");
  }

  const escapedUrl = url.href
    .replaceAll("&", "&amp;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");

  return `<a class="download-button" href="${escapedUrl}">${label}</a>`;
}

export async function buildPage() {
  const config = JSON.parse(await readFile(new URL("site.config.json", root), "utf8"));
  const template = await readFile(new URL("src/index.html", root), "utf8");
  const html = template.replace("<!-- WINDOWS_DOWNLOAD -->", () =>
    renderDownload(config.windowsInstallerUrl),
  );

  // Only this app's public assets and rendered page enter the deployment artifact.
  await rm(output, { recursive: true, force: true });
  await mkdir(output, { recursive: true });
  await cp(new URL("public/", root), output, { recursive: true });
  await Promise.all([
    writeFile(new URL("index.html", output), html),
    copyFile(new URL("src/page.css", root), new URL("page.css", output)),
    copyFile(new URL("src/tokens.css", root), new URL("tokens.css", output)),
  ]);

  return output;
}

if (import.meta.main) {
  await buildPage();
  console.log("Built apps/page/dist. No desktop source or runtime dependencies are included.");
}
