// Before the first paint, the theme of the last start (kept by `theme.ts`
// under `captuwured.theme`), or the one a first launch would choose (no white
// flash in dark mode, no Captuwured frame for a Système theme); `theme.ts`
// then applies the one of `config.toml`. A file of its own, not inline: the
// CSP of the app only allows scripts of the app. Kept in step with
// `rememberedTheme` and `resolveTheme` of `theme.ts`.
;(function () {
  var themes = ['system-light', 'system-dark', 'captuwured-light', 'captuwured-dark']
  var kept = null
  try {
    kept = localStorage.getItem('captuwured.theme')
  } catch (e) {
    kept = null
  }
  var dark = matchMedia('(prefers-color-scheme: dark)').matches
  document.documentElement.setAttribute(
    'data-theme',
    themes.indexOf(kept) >= 0 ? kept : dark ? 'captuwured-dark' : 'captuwured-light',
  )
})()
