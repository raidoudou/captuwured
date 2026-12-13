import { resolve } from 'node:path'
import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vitest/config'

const root = import.meta.dirname

// Three pages, one per Tauri window. Port 1420 is the `build.devUrl` of tauri.conf.json.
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
      input: {
        library: resolve(root, 'library.html'),
        settings: resolve(root, 'settings.html'),
        editor: resolve(root, 'editor.html'),
      },
    },
  },
  test: {
    include: ['src/**/*.test.ts'],
  },
})
