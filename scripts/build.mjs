import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { gzipSync } from 'node:zlib';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const rootDir = fileURLToPath(new URL('../', import.meta.url));
process.chdir(rootDir);

// Compile Rust WASM + generate wasm-bindgen glue + wasm-opt -Oz
await import('./rust.mjs');

const readUtf8 = (relPath) => readFile(path.join(rootDir, relPath), 'utf8');

const [html, css, plotJs, appJs, wasmJs, wasmBytes] = await Promise.all([
  readUtf8('web/index.html'),
  readUtf8('web/styles.css'),
  readUtf8('web/plot.js'),
  readUtf8('web/app.js'),
  readUtf8('.engine/nmr-wasm/nmr_wasm.js'),
  readFile(path.join(rootDir, '.engine/nmr-wasm/nmr_wasm_bg.wasm')),
]);

const wasmGzipB64 = gzipSync(wasmBytes, { level: 9 }).toString('base64');

// Convert generated wasm-bindgen ESM glue into an in-memory module object
const wrappedWasmJs = wasmJs
  .replace(/^export function /gm, 'function ')
  .replace(/^export\s*\{[^}]*\};\s*$/gm, '');

const wasmFactoryBlock = `
const __nmrWasmMod = (() => {
${wrappedWasmJs}
  return {
    initSync,
    default: __wbg_init,
    list_presets_json,
    list_comparison_presets_json,
    fit_titration_json,
    sample_curves_json,
    fit_comparison_json,
    sample_comparison_curves_json,
  };
})();
globalThis.__NMR_WASM_EMBEDDED__ = __nmrWasmMod;
globalThis.__NMR_WASM_GZIP__ = true;
globalThis.__NMR_WASM_BYTES_B64__ = ${JSON.stringify(wasmGzipB64)};
`;

// Convert web/plot.js ESM into scoped exports
const strippedPlotJs = plotJs.replace(/^export\s+(?=(?:async\s+)?function\b)/gm, '');
const plotBlock = `
const {
  readThemePalette,
  renderInteractivePlot,
  serializeStandaloneSvg,
  exportPng300Dpi,
} = (() => {
${strippedPlotJs}
  return {
    readThemePalette,
    renderInteractivePlot,
    serializeStandaloneSvg,
    exportPng300Dpi,
  };
})();
`;

// Strip static import in web/app.js since plot helpers are bound above
const strippedAppJs = appJs.replace(
  /^\s*import\s*\{[^}]*\}\s*from\s*['"]\.\/plot\.js['"];?\s*$/m,
  '',
);

const bundledJs = `(() => {\n'use strict';\n${wasmFactoryBlock}\n${plotBlock}\n${strippedAppJs}\n})();\n`;

// Syntax-check bundled JS at build time
new Function(bundledJs);

const inlineCss = `<style>\n${css}\n</style>`;
const inlineJs = `<script>\n${bundledJs.replace(/<\/script/gi, '<\\/script')}\n</script>`;

if (!html.includes('<link rel="stylesheet" href="./styles.css" />')) {
  throw new Error('Expected <link rel="stylesheet" href="./styles.css" /> in web/index.html');
}
if (!html.includes('<script type="module" src="./app.js"></script>')) {
  throw new Error('Expected <script type="module" src="./app.js"></script> in web/index.html');
}

const outHtml = html
  .replace('<link rel="stylesheet" href="./styles.css" />', () => inlineCss)
  .replace('<script type="module" src="./app.js"></script>', () => inlineJs);

// Allow XML SVG namespace and the static GitHub repo link in the top bar, while forbidding any external assets/CDNs.
const externalCheck = outHtml
  .replaceAll('http://www.w3.org/2000/svg', '')
  .replaceAll('https://github.com/zogentry/saturation-binding-depletion-calculator', '');
if (/https?:\/\/|cdn\.|unpkg\.|jsdelivr|fonts\.googleapis/i.test(externalCheck)) {
  throw new Error('Offline bundle must not contain external HTTP/CDN URLs.');
}

await mkdir(path.join(rootDir, 'dist'), { recursive: true });
await writeFile(path.join(rootDir, 'dist', 'index.html'), outHtml, 'utf8');

const sizeKb = (Buffer.byteLength(outHtml, 'utf8') / 1024).toFixed(1);
console.log(`Built self-contained offline dist/index.html (${sizeKb} KB)`);
