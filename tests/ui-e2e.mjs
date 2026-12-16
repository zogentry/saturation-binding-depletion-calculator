import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const rootDir = fileURLToPath(new URL('../', import.meta.url));
const distHtmlPath = path.join(rootDir, 'dist', 'index.html');
const distFileUrl = pathToFileURL(distHtmlPath).href;

const LIGHT_SCREENSHOT = '/tmp/nmr-csp-light-compare.png';
const DARK_SCREENSHOT = '/tmp/nmr-csp-dark-norm-logx.png';

async function loadPlaywright() {
  const customPath = process.env.PLAYWRIGHT_PATH;
  if (customPath) {
    const resolved = path.isAbsolute(customPath)
      ? customPath
      : path.resolve(rootDir, customPath);
    const entry = resolved.endsWith('.js') || resolved.endsWith('.mjs') || resolved.endsWith('.cjs')
      ? resolved
      : path.join(resolved, 'index.js');
    const mod = await import(pathToFileURL(entry).href);
    return mod.chromium ? mod : mod.default;
  }
  const mod = await import('playwright');
  return mod.chromium ? mod : mod.default;
}

async function launchChromium(chromium) {
  const envExec = process.env.PLAYWRIGHT_EXECUTABLE_PATH;
  if (envExec && fs.existsSync(envExec)) {
    return chromium.launch({ headless: true, executablePath: envExec });
  }
  try {
    return await chromium.launch({ headless: true });
  } catch (err) {
    const candidates = ['/usr/bin/google-chrome', '/usr/bin/chromium', '/usr/bin/chromium-browser'];
    for (const candidate of candidates) {
      if (fs.existsSync(candidate)) {
        return chromium.launch({ headless: true, executablePath: candidate });
      }
    }
    throw err;
  }
}

async function main() {
  const { chromium } = await loadPlaywright();
  const browser = await launchChromium(chromium);

  const consoleErrors = [];
  const pageErrors = [];
  const externalRequests = [];

  try {
    const context = await browser.newContext({
      viewport: { width: 1440, height: 1020 },
      acceptDownloads: true,
    });
    const page = await context.newPage();

    page.on('console', (msg) => {
      if (msg.type() === 'error') {
        consoleErrors.push(msg.text());
      }
    });
    page.on('pageerror', (err) => {
      pageErrors.push(String(err));
    });
    page.on('request', (req) => {
      const url = req.url();
      if (/^https?:\/\//i.test(url)) {
        externalRequests.push(url);
      }
    });

    await page.goto(distFileUrl, { waitUntil: 'load' });
    await page.waitForFunction(() => globalThis.__nmrAppReady === true, null, { timeout: 15000 });
    await page.waitForSelector('#plot-stage svg .nmr-data-point');

    // 1. Verify default preloaded 2-curve comparison ("depletion-vs-aggregation")
    const initialState = await page.evaluate(() => {
      const cards = [...document.querySelectorAll('.curve-summary-card')];
      const diagPills = cards.map((c) => {
        const pill = c.querySelector('.diag-pill');
        return {
          text: pill?.textContent?.trim() || '',
          severity: pill?.dataset.severity || '',
          textTransform: pill ? getComputedStyle(pill).textTransform : '',
        };
      });
      const modelRows = document.querySelectorAll('#model-table tbody tr').length;
      const pointIdxs = [...document.querySelectorAll('#points-table tbody tr td:first-child')].map(
        (td) => td.textContent.trim(),
      );
      const c1Pts = document.querySelectorAll('#plot-stage svg circle.nmr-data-point[data-curve-index="1"]').length;
      const c2Pts = document.querySelectorAll('#plot-stage svg polygon.nmr-data-point[data-curve-index="2"]').length;
      const curvePaths = document.querySelectorAll('#plot-stage svg path[data-curve]').length;
      const deltaVisible = !document.getElementById('comparison-delta-bar').classList.contains('hidden');
      const deltaText = document.getElementById('comparison-delta-bar').textContent.trim();
      const report = globalThis.__nmrLastReport;
      return {
        cardCount: cards.length,
        diagPills,
        modelRows,
        pointIdxs,
        c1Pts,
        c2Pts,
        curvePaths,
        deltaVisible,
        deltaText,
        c1HillN: report?.curves?.[0]?.report?.quad_hill?.hill_n?.value,
        c1SimpleN: report?.curves?.[0]?.report?.simple_hill?.hill_n?.value,
        c2HillN: report?.curves?.[1]?.report?.quad_hill?.hill_n?.value,
        c1Kd: report?.curves?.[0]?.report?.quad_hill?.kd?.value,
        c2Kd: report?.curves?.[1]?.report?.quad_hill?.kd?.value,
      };
    });

    assert.equal(initialState.cardCount, 2, 'Expected 2 side-by-side summary cards on initial load');
    assert.equal(initialState.diagPills[0].severity, 'clean', 'Curve #1 should be Clean 1:1');
    assert.equal(initialState.diagPills[1].severity, 'risk', 'Curve #2 should be Aggregation Risk');
    assert.notEqual(
      initialState.diagPills[0].textTransform,
      'uppercase',
      'Diagnostic pill must not force uppercase (must preserve lowercase n)',
    );
    assert.ok(
      initialState.diagPills[0].text.includes('n '),
      `Expected lowercase "n" in diagnostic pill, got "${initialState.diagPills[0].text}"`,
    );
    assert.equal(initialState.modelRows, 6, 'Expected 6 rows in Model Comparison table (3 models x 2 curves)');
    assert.equal(initialState.pointIdxs.length, 20, 'Expected 20 rows in Point-by-Point table');
    assert.equal(initialState.pointIdxs[0], '1.1');
    assert.equal(initialState.pointIdxs[9], '1.10');
    assert.equal(initialState.pointIdxs[10], '2.1');
    assert.equal(initialState.pointIdxs[19], '2.10');
    assert.equal(initialState.c1Pts, 10, 'Expected 10 circle markers for Curve #1');
    assert.equal(initialState.c2Pts, 10, 'Expected 10 diamond markers for Curve #2');
    assert.equal(initialState.curvePaths, 6, 'Expected 6 fitted model paths (3 models x 2 curves)');
    assert.equal(initialState.deltaVisible, true, 'Expected Comparison Delta bar visible');
    assert.ok(initialState.deltaText.includes('K_d (#2 / #1)'), 'Delta bar should show Kd ratio');
    assert.ok(initialState.c1HillN > 0.9 && initialState.c1HillN < 1.12, `Curve #1 n_corr=${initialState.c1HillN}`);
    assert.ok(initialState.c1SimpleN > 1.30, `Curve #1 Simple Hill n=${initialState.c1SimpleN}`);
    assert.ok(initialState.c2HillN > 1.75 && initialState.c2HillN < 2.15, `Curve #2 n_corr=${initialState.c2HillN}`);

    // Capture Light Theme comparison screenshot before interactive mutations
    await page.screenshot({ path: LIGHT_SCREENSHOT, fullPage: true });

    // 2. Interactive hover tooltip verification
    const svgBox = await page.locator('#plot-stage svg').boundingBox();
    assert.ok(svgBox && svgBox.width > 500, 'Plot SVG should render with full width');
    await page.mouse.move(svgBox.x + svgBox.width * 0.25, svgBox.y + svgBox.height * 0.35);
    await page.waitForSelector('#plot-tooltip:not(.hidden)');
    const tooltipText = await page.locator('#plot-tooltip').textContent();
    assert.ok(tooltipText.includes('#1.') || tooltipText.includes('#2.'), 'Tooltip must display curve/point index');
    assert.ok(tooltipText.includes('[L]_free (Q+H):'), 'Tooltip must display [L]_free');
    assert.ok(tooltipText.includes('Depletion:'), 'Tooltip must display % Depletion');
    await page.mouse.move(10, 10);

    // 3. Test Protein Conc. Control comparison preset (same Kd = 35 uM at [P]_t = 20 vs 100 uM)
    await page.click('.preset-btn[data-pair-id="protein-conc-control"]');
    const ptCtrl = await page.evaluate(() => {
      const r = globalThis.__nmrLastReport;
      return {
        kd1: r.curves[0].report.williamson_quad.kd.value,
        kd2: r.curves[1].report.williamson_quad.kd.value,
        ratio: r.comparison.kd_ratio_2_over_1,
        simpleKd1: r.curves[0].report.simple_hill.kd.value,
        simpleKd2: r.curves[1].report.simple_hill.kd.value,
        simpleHill1: r.curves[0].report.simple_hill.hill_n.value,
        simpleHill2: r.curves[1].report.simple_hill.hill_n.value,
      };
    });
    assert.ok(Math.abs(ptCtrl.kd1 - 35) < 4, `Expected Low [P]_t Quad Kd ~ 35, got ${ptCtrl.kd1}`);
    assert.ok(Math.abs(ptCtrl.kd2 - 35) < 4, `Expected High [P]_t Quad Kd ~ 35, got ${ptCtrl.kd2}`);
    assert.ok(
      ptCtrl.simpleKd2 > ptCtrl.simpleKd1 * 1.4,
      `High [P]_t should shift Simple Hill Kd sharply (${ptCtrl.simpleKd1} vs ${ptCtrl.simpleKd2})`,
    );
    assert.ok(
      ptCtrl.simpleHill2 > ptCtrl.simpleHill1 + 0.2,
      `High [P]_t should inflate Simple Hill n (${ptCtrl.simpleHill1} vs ${ptCtrl.simpleHill2})`,
    );

    // 4. Test segmented #1 / #2 switching + independent editing + single mock curve loading
    await page.click('.preset-btn[data-pair-id="depletion-vs-aggregation"]');
    await page.click('#curve-tab-2');
    assert.equal(await page.inputValue('#curve-label-input'), 'Mock Steep / Aggregator');
    assert.equal(await page.textContent('#mock-target-hint'), '→ active #2');

    // Load mock-6 into Curve #2 only
    await page.click('.preset-btn[data-preset-id="mock-6"]');
    const afterSingleLoad = await page.evaluate(() => ({
      c1Label: globalThis.__nmrLastReport.curves[0].label,
      c2Label: globalThis.__nmrLastReport.curves[1].label,
      c2Kd: globalThis.__nmrLastReport.curves[1].report.quad_hill.kd.value,
    }));
    assert.equal(afterSingleLoad.c1Label, 'Mock 1:1 Depleted', 'Curve #1 should remain untouched');
    assert.equal(afterSingleLoad.c2Label, 'Weak 1:1 Control', 'Curve #2 should update to mock-6');
    assert.ok(afterSingleLoad.c2Kd > 180 && afterSingleLoad.c2Kd < 300, `Expected mock-6 Kd ~ 240, got ${afterSingleLoad.c2Kd}`);

    // Independent validation error handling on Curve #2
    await page.fill('#pt-input', '-10');
    await page.click('#fit-now-btn');
    await page.waitForSelector('#validation-error:not(.hidden)');
    const errMsg = await page.textContent('#validation-error');
    assert.ok(errMsg.includes('Curve #2'), `Expected Curve #2 validation message, got: ${errMsg}`);

    // Test 2-Col TSV/CSV tab switch and back
    await page.click('#tab-paste');
    assert.equal(await page.isVisible('#panel-paste'), true);
    await page.click('#tab-separate');
    assert.equal(await page.isVisible('#panel-separate'), true);

    // Reload default pair to clear error
    await page.click('.preset-btn[data-pair-id="depletion-vs-aggregation"]');
    assert.equal(await page.isHidden('#validation-error'), true);

    // 5. Test Compare 2 Curves toggle OFF -> single curve mode -> back ON
    await page.uncheck('#compare-mode-toggle');
    const singleMode = await page.evaluate(() => ({
      cardCount: document.querySelectorAll('.curve-summary-card').length,
      modelRows: document.querySelectorAll('#model-table tbody tr').length,
      pointRows: document.querySelectorAll('#points-table tbody tr').length,
      tab2Disabled: document.getElementById('curve-tab-2').disabled,
      deltaHidden: document.getElementById('comparison-delta-bar').classList.contains('hidden'),
    }));
    assert.equal(singleMode.cardCount, 1);
    assert.equal(singleMode.modelRows, 3);
    assert.equal(singleMode.pointRows, 10);
    assert.equal(singleMode.tab2Disabled, true);
    assert.equal(singleMode.deltaHidden, true);

    await page.check('#compare-mode-toggle');
    assert.equal(await page.locator('.curve-summary-card').count(), 2);

    // 6. Test Point-by-Point filters & sorting
    await page.click('#filter-c1-btn');
    const c1FilterIdxs = await page.locator('#points-table tbody tr td:first-child').allTextContents();
    assert.equal(c1FilterIdxs.length, 10);
    assert.ok(c1FilterIdxs.every((t) => t.startsWith('1.')));

    await page.click('#filter-c2-btn');
    const c2FilterIdxs = await page.locator('#points-table tbody tr td:first-child').allTextContents();
    assert.equal(c2FilterIdxs.length, 10);
    assert.ok(c2FilterIdxs.every((t) => t.startsWith('2.')));

    await page.click('#filter-all-btn');
    await page.click('#sort-conc-btn');
    const sortedRows = await page.locator('#points-table tbody tr td:first-child').allTextContents();
    assert.equal(sortedRows.length, 20);
    assert.equal(sortedRows[0], '1.1');
    assert.equal(sortedRows[1], '2.1');
    await page.click('#sort-input-btn');

    // 7. Test Methods & Equations drawer
    await page.click('#methods-toggle');
    assert.equal(await page.isVisible('#methods-drawer'), true);
    await page.click('#methods-toggle');
    assert.equal(await page.isHidden('#methods-drawer'), true);

    // 8. Test Normalized Δδ / Δδ_max + Log10 X + Dark Theme and capture dark screenshot
    await page.click('#y-norm-btn');
    await page.click('#scale-log-btn');
    await page.click('#theme-toggle');

    const darkNormLogState = await page.evaluate(() => {
      const theme = document.documentElement.getAttribute('data-theme');
      const labels = [...document.querySelectorAll('#plot-stage svg text')].map((n) => n.textContent.trim());
      return {
        theme,
        hasNormYAxis: labels.some((t) => t.includes('Normalized CSP')),
        hasBreakMark: labels.includes('//'),
      };
    });
    assert.equal(darkNormLogState.theme, 'dark');
    assert.equal(darkNormLogState.hasNormYAxis, true, 'Normalized mode should update Y-axis label');
    assert.equal(darkNormLogState.hasBreakMark, true, 'Log10 X mode with [L]=0 should show axis break //');

    await page.screenshot({ path: DARK_SCREENSHOT, fullPage: true });

    // 9. Test all export buttons (SVG, PNG, CSV, JSON, Markdown)
    await page.click('#export-svg-btn');
    await page.click('#export-csv-btn');
    await page.click('#export-json-btn');
    await page.click('#copy-md-btn');

    const [pngDownload] = await Promise.all([
      page.waitForEvent('download'),
      page.click('#export-png-btn'),
    ]);
    assert.ok(pngDownload.suggestedFilename().endsWith('.png'));

    const exportsCheck = await page.evaluate(() => ({
      svg: globalThis.__nmrLastExportedSvg || '',
      csv: globalThis.__nmrLastExportedCsv || '',
      json: globalThis.__nmrLastExportedJson || '',
      md: globalThis.__nmrLastMarkdownSummary || '',
    }));

    assert.ok(exportsCheck.svg.startsWith('<?xml version="1.0"'), 'Exported SVG must have XML header');
    assert.ok(!exportsCheck.svg.includes('data-interactive="true"'), 'Exported SVG must strip interactive crosshair');
    assert.ok(exportsCheck.csv.includes('1.1,1,') && exportsCheck.csv.includes('2.1,2,'), 'CSV must include indexed rows 1.1 and 2.1');
    const parsedJson = JSON.parse(exportsCheck.json);
    assert.equal(parsedJson.curves.length, 2);
    assert.ok(parsedJson.comparison && Number.isFinite(parsedJson.comparison.kd_ratio_2_over_1));
    assert.ok(exportsCheck.md.includes('## NMR CSP Ligand-Depletion Fit Summary'));
    assert.ok(exportsCheck.md.includes('#1 Mock 1:1 Depleted') && exportsCheck.md.includes('#2 Mock Steep / Aggregator'));

    // 10. Verify zero runtime/console/network errors
    assert.deepEqual(consoleErrors, [], `Unexpected console errors: ${consoleErrors.join('; ')}`);
    assert.deepEqual(pageErrors, [], `Unexpected page errors: ${pageErrors.join('; ')}`);
    assert.deepEqual(externalRequests, [], `Offline bundle made external requests: ${externalRequests.join(', ')}`);

    console.log(
      `UI E2E PASSED (2-curve comparison, segmented #1/#2 editing, normalized+logX+dark, exports, 0 errors)\n` +
        `Screenshots:\n  - ${LIGHT_SCREENSHOT}\n  - ${DARK_SCREENSHOT}`,
    );
  } finally {
    await browser.close();
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
