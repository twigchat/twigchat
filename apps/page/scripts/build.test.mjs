import assert from "node:assert/strict";
import { readFile, readdir } from "node:fs/promises";
import { test } from "node:test";
import { buildPage, renderDownload } from "./build.mjs";

test("the public artifact contains only the page and its self-contained resources", async () => {
  const output = await buildPage();
  const files = (await readdir(output, { recursive: true })).map((file) =>
    file.replaceAll("\\", "/"),
  );

  assert.deepEqual(
    files.sort(),
    [
      ".nojekyll",
      "assets",
      "assets/accounts.png",
      "assets/chatter-history.png",
      "assets/fonts",
      "assets/fonts/Inter-Medium.ttf",
      "assets/fonts/Inter-Regular.ttf",
      "assets/message-filters.png",
      "assets/okayeg.png",
      "assets/player-and-chat.png",
      "index.html",
      "licenses",
      "licenses/Inter-OFL.txt",
      "page.css",
      "tokens.css",
    ].sort(),
  );

  const html = await readFile(new URL("index.html", output), "utf8");
  assert.doesNotMatch(html, /WINDOWS_DOWNLOAD|apps\/desktop|\.scratch|<script/);
  assert.doesNotMatch(html, /(?:src|href)="\//);
});

test("the unreleased download is disabled and explains availability", () => {
  const html = renderDownload(null);

  assert.match(html, /<button[^>]+disabled[^>]+aria-describedby="download-status"/);
  assert.match(html, /id="download-status"[^>]*>Windows download isn't available yet\./);
  assert.doesNotMatch(html, /href=/);
});

test("a configured installer becomes a real, escaped HTTPS link", () => {
  const html = renderDownload("https://example.com/Twigchat-setup.exe?one=1&two=2");

  assert.match(
    html,
    /<a class="download-button" href="https:\/\/example.com\/Twigchat-setup.exe\?one=1&amp;two=2"/,
  );
  assert.doesNotMatch(html, /disabled|download-status/);

  for (const url of [
    "",
    undefined,
    "http://example.com/setup.exe",
    "javascript:alert(1)",
    "https://secret@example.com/setup.exe",
  ]) {
    assert.throws(() => renderDownload(url));
  }
});
