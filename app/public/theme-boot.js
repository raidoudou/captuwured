// Before the first paint, the theme of the last start (kept by `theme.ts`
// under `captuwured.theme`, with the colours of a theme add-on under
// `captuwured.theme.tokens`), or the one a first launch would choose (no
// white flash in dark mode, no Captuwured frame for a Système theme);
// `theme.ts` then applies the one of `config.toml`. A file of its own, not
// inline: the CSP of the app only allows scripts of the app. Kept in step
// with `rememberedTheme`, `rememberedTokens` and `resolveTheme` of `theme.ts`.
;(function () {
  var themes = ['system-light', 'system-dark', 'captuwured-light', 'captuwured-dark']
  var kept = null
  var tokens = null
  try {
    kept = localStorage.getItem('captuwured.theme')
    if (/^addon:[a-z0-9][a-z0-9-]{1,46}[a-z0-9]:(light|dark)$/.test(kept || '')) {
      tokens = JSON.parse(localStorage.getItem('captuwured.theme.tokens') || 'null')
      if (!tokens || (tokens.base !== 'system-light' && tokens.base !== 'system-dark') || !tokens.tokens) {
        tokens = null
      }
    }
  } catch (e) {
    kept = null
    tokens = null
  }
  var root = document.documentElement
  // The style add-on of the last start (`captuwured.style`, its CSS under
  // `captuwured.style.css`), in the `<style>` `style.ts` then keeps. Kept in
  // step with `rememberedStyle` of `style.ts`.
  try {
    var style = /^addon:([a-z0-9][a-z0-9-]{1,46}[a-z0-9])$/.exec(localStorage.getItem('captuwured.style') || '')
    var sheet = style && JSON.parse(localStorage.getItem('captuwured.style.css') || 'null')
    if (sheet && sheet.id === style[1] && typeof sheet.css === 'string') {
      var element = document.createElement('style')
      element.id = 'captuwured-style'
      element.textContent = '@layer base, windows11, style;\n' + sheet.css
      document.head.appendChild(element)
    }
  } catch (e) {
    // Windows 11 until the core answers.
  }
  if (tokens) {
    root.setAttribute('data-theme', tokens.base)
    for (var name in tokens.tokens) {
      if (name.indexOf('--') === 0 && typeof tokens.tokens[name] === 'string') {
        root.style.setProperty(name, tokens.tokens[name])
      }
    }
    return
  }
  var dark = matchMedia('(prefers-color-scheme: dark)').matches
  root.setAttribute('data-theme', themes.indexOf(kept) >= 0 ? kept : dark ? 'captuwured-dark' : 'captuwured-light')
})()
