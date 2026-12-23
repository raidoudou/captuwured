// The plugin in one file, with the licences of what it holds, and the images of its keys.
import { build } from "esbuild";
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { icon } from "./src/images.ts";

const out = "xyz.raidtech.captuwured.sdPlugin";
const { metafile } = await build({
  entryPoints: ["src/plugin.ts"],
  outfile: `${out}/bin/plugin.js`,
  bundle: true,
  platform: "node",
  target: "node24",
  format: "esm",
  metafile: true,
  legalComments: "none",
  // `ws` is CommonJS: it asks for the modules of Node with `require`.
  banner: { js: 'import { createRequire } from "node:module"; const require = createRequire(import.meta.url);' },
});
writeFileSync(`${out}/bin/package.json`, '{ "type": "module" }\n');

const packages = new Set(Object.keys(metafile.inputs).flatMap((file) => /.*node_modules\/(?:@[^/]+\/)?[^/]+/.exec(file)?.[0] ?? []));
const licences = [...packages].sort().map((dir) => {
  const { name, version, license } = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
  const file = readdirSync(dir).find((each) => /^licen[sc]e/i.test(each));
  if (!file) throw new Error(`no licence file in ${dir}`);
  return `${name} ${version} (${license})\n\n${readFileSync(join(dir, file), "utf8").trim()}\n`;
});
const own = "The Captuwured plugin is under the GNU GPL, version 3 or later:\nhttps://github.com/raidoudou/captuwured\n";
writeFileSync(`${out}/bin/licenses.txt`, [own, ...licences].join(`\n${"-".repeat(72)}\n\n`));

mkdirSync(`${out}/imgs/keys`, { recursive: true });
for (const name of ["clip", "screenshot", "start", "latest"]) writeFileSync(`${out}/imgs/keys/${name}.svg`, icon(name, false));
