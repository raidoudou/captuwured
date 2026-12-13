// Before the first paint, the theme of Windows (no white flash in dark
// mode); `theme.ts` then applies the one of `config.toml`. A file of its
// own, not inline: the CSP of the app only allows scripts of the app.
document.documentElement.setAttribute(
  'data-theme',
  matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light',
)
