import { resolve } from 'node:path'
import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vitest/config'

const root = import.meta.dirname

// Two pages: the window of the app (its pages are Svelte components) and the notification window
// (`toasts.rs`). Port 1420 is the `build.devUrl` of tauri.conf.json.
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ['**/src-tauri/**'] },
  },
  build: {
    rollupOptions: {
      input: { main: resolve(root, 'index.html'), toast: resolve(root, 'toast.html') },
    },
  },
  test: {
    include: ['src/**/*.test.ts'],
  },
})
