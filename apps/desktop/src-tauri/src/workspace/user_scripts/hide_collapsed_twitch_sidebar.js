// ==UserScript==
// @name         Hide collapsed Twitch sidebar
// @match        https://*.twitch.tv/*
// @run-at       document-end
// @noframes
// @grant        none
// ==/UserScript==

(() => {
  const stylesheet = new CSSStyleSheet()
  stylesheet.replaceSync('[data-a-target="side-nav-bar-collapsed"] { display: none !important; }')
  document.adoptedStyleSheets.push(stylesheet)
})()
