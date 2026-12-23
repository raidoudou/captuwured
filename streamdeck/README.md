# Captuwured on a Stream Deck (experimental)

A plugin for the Stream Deck software, on the pipe Captuwured serves to the programs of the same Windows user
(`app/src-tauri/src/remote/`). What it does and how to install it: `docs/guide.md`, "Stream Deck".

- `src/link.ts`: the pipe. `src/deck.ts`: what the keys show and do. `src/images.ts`: their pictures.
  `src/plugin.ts`: the SDK of Elgato.
- `xyz.raidtech.captuwured.sdPlugin/`: the manifest, the texts and the icons; `bin/` and `imgs/keys/` are built.

`npm test` builds the plugin and runs it between a stand-in for the Stream Deck and one for Captuwured. `npm run check`
checks the types. `CAPTUWURED_REMOTE_PIPE` names another pipe, for a test build. No physical Stream Deck has been tried.
