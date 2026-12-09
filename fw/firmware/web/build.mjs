// Builds the page the firmware serves: src/ bundled into one HTML file.
//
//     node build.mjs <outdir>            # once; fw/firmware/build.rs runs this
//     node build.mjs <outdir> --watch    # again on every change in src/
//
// The Svelte app (from src/main.js) and src/style.css are bundled and minified
// by esbuild and inlined into src/index.html, replacing its <link> and
// <script> tags. Writes <outdir>/index.html and <outdir>/index.html.gz; the
// firmware embeds the .gz. Images are not inlined: the firmware serves them as
// separate files.

import { build } from 'esbuild';
import sveltePlugin from 'esbuild-svelte';
import { mkdirSync, readFileSync, watch, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync, constants } from 'node:zlib';

const SRC = join(dirname(fileURLToPath(import.meta.url)), 'src');
// A void element: <link ...> and <link ... /> are the same (oxfmt writes the latter).
const LINK = /<link rel="stylesheet" href="style\.css"\s*\/?>/;
const SCRIPT = '<script type="module" src="main.js"></script>';

const [outdir, flag] = process.argv.slice(2);
if (!outdir || (flag && flag !== '--watch')) {
  console.error('usage: node build.mjs <outdir> [--watch]');
  process.exit(2);
}

async function bundle(entry, options = {}) {
  const result = await build({
    entryPoints: [join(SRC, entry)],
    bundle: true,
    minify: true,
    write: false,
    target: 'es2020',
    logLevel: 'warning',
    ...options,
  });
  return result.outputFiles[0].text.trim();
}

// Replaces exactly one occurrence of a string or a regex (without capture
// groups, which split() would splice in), so a renamed tag fails the build.
function replaceOnce(html, from, to) {
  const parts = html.split(from);
  if (parts.length !== 2) throw new Error(`src/index.html: expected one ${from}`);
  return parts[0] + to + parts[1];
}

async function buildPage() {
  const js = await bundle('main.js', {
    format: 'esm',
    // 'production' makes esm-env's DEV a constant false, so dev-only code is dropped.
    conditions: ['svelte', 'browser', 'production'],
    // Each component's own (scoped) styles are injected by the bundle;
    // style.css holds only the page-wide and shared ones.
    plugins: [sveltePlugin({ compilerOptions: { css: 'injected' } })],
  });
  // url(bg.jpg) etc. stay as they are, served next to the page.
  const css = await bundle('style.css', { external: ['*.jpg', '*.png'] });

  // Comments and indentation go; a whitespace run stays whitespace, so the
  // rendering doesn't change. Done before inlining, to leave the code alone.
  let html = readFileSync(join(SRC, 'index.html'), 'utf8')
    .replace(/<!--[\s\S]*?-->/g, '')
    .replace(/\n\s+/g, '\n');
  html = replaceOnce(html, LINK, `<style>${css}</style>`);
  html = replaceOnce(html, SCRIPT, `<script type="module">${js.replaceAll('</script', '<\\/script')}</script>`);

  mkdirSync(outdir, { recursive: true });
  writeFileSync(join(outdir, 'index.html'), html);
  const gz = gzipSync(html, { level: constants.Z_BEST_COMPRESSION });
  writeFileSync(join(outdir, 'index.html.gz'), gz);
  console.log(`index.html: ${html.length} B, gzipped ${gz.length} B`);
}

if (!flag) {
  try {
    await buildPage();
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
} else {
  // Rebuild everything on any change: it takes a fraction of a second.
  let pending = null;
  const rebuild = () => buildPage().catch(e => console.error(e.message));
  await rebuild();
  watch(SRC, { recursive: true }, () => {
    clearTimeout(pending);
    pending = setTimeout(rebuild, 50);
  });
  console.log(`watching ${SRC}`);
}
