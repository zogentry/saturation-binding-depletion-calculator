import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const rootDir = fileURLToPath(new URL('../', import.meta.url));
const distHtmlPath = path.join(rootDir, 'dist', 'index.html');
const distFileUrl = pathToFileURL(distHtmlPath).href;

const LIGHT_SLIDE_SCREENSHOT = '/tmp/satbind-v121-slide-light.png';
const DARK_SLIDE_SCREENSHOT = '/tmp/satbind-v121-slide-dark-logx.png';
const EXPANDED_SCREENSHOT = '/tmp/satbind-v121-expanded-editor.png';

async function loadPlaywright() {
  const customPath = process.env.PLAYWRIGHT_PATH;
  if (customPath) {
    const resolved = path.isAbsolute(customPath)
      ? customPath
      : path.resolve(rootDir, customPath);
    const entry =
      resolved.endsWith('.js') || resolved.endsWith('.mjs') || resolved.endsWith('.cjs')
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
      viewport: { width: 1440, height: 900 },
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

    // 1. Verify collapsed progressive-disclosure initial state & compact TerraBind-Mint slide
    const initialState = await page.evaluate(() => {
      const editorHidden = document.getElementById('editor-drawer').classList.contains('hidden');
      const tablesHidden = document.getElementById('tables-drawer').classList.contains('hidden');
      const methodsHidden = document.getElementById('methods-drawer').classList.contains('hidden');
      const exportHidden = document.getElementById('export-menu').classList.contains('hidden');

      const punchline = document.getElementById('slide-punchline')?.textContent?.trim() || '';
      const takeawayItems = [...document.querySelectorAll('#slide-takeaways .takeaway-item')];
      const diagPills = takeawayItems.map((li) => {
        const pill = li.querySelector('.diag-pill');
        return {
          text: pill?.textContent?.trim() || '',
          severity: pill?.dataset.severity || '',
          textTransform: pill ? getComputedStyle(pill).textTransform : '',
        };
      });

      const summaryRows = [...document.querySelectorAll('#slide-summary-table tbody tr')];
      const heroRows = summaryRows.filter((tr) => tr.classList.contains('hero-row'));
      const firstCellStyle = summaryRows[0]?.querySelector('td')
        ? getComputedStyle(summaryRows[0].querySelector('td'))
        : null;
      const booktabsWrap = document.querySelector('#slide-summary-table')?.closest('.booktabs-wrap');
      const tableOverflowX = booktabsWrap
        ? booktabsWrap.scrollWidth > booktabsWrap.clientWidth + 1
        : false;

      const spines = document.querySelectorAll('#plot-stage svg line.nmr-spine').length;
      const panelBoxes = document.querySelectorAll('#plot-stage svg rect.nmr-panel').length;
      const svgBgRect = document.querySelector('#plot-stage svg rect.nmr-bg');
      const svgBgFill = svgBgRect ? getComputedStyle(svgBgRect).fill : '';

      const c1Pts = document.querySelectorAll('#plot-stage svg circle.nmr-data-point[data-curve-index="1"]').length;
      const c2Pts = document.querySelectorAll('#plot-stage svg polygon.nmr-data-point[data-curve-index="2"]').length;
      const curvePaths = document.querySelectorAll('#plot-stage svg path[data-curve]').length;

      const modelRows = document.querySelectorAll('#model-table tbody tr').length;
      const pointIdxs = [...document.querySelectorAll('#points-table tbody tr td:first-child')].map(
        (td) => td.textContent.trim(),
      );

      const svgRect = document.querySelector('#plot-stage svg')?.getBoundingClientRect();
      const controlsRect = document.querySelector('.plot-controls-strip')?.getBoundingClientRect();
      const slideFootnote = document.getElementById('slide-footnote')?.getBoundingClientRect();

      const h1Text = document.querySelector('h1')?.textContent?.trim() || '';
      const ghHref = document.getElementById('github-link')?.getAttribute('href') || '';
      const yAxisLabels = [...document.querySelectorAll('#plot-stage svg text.nmr-label')].map((n) =>
        n.textContent.trim(),
      );

      const report = globalThis.__nmrLastReport;
      return {
        editorHidden,
        tablesHidden,
        methodsHidden,
        exportHidden,
        punchline,
        takeawayCount: takeawayItems.length,
        diagPills,
        summaryRowCount: summaryRows.length,
        heroRowCount: heroRows.length,
        cellBorderLeftWidth: firstCellStyle?.borderLeftWidth || '0px',
        cellBorderRightWidth: firstCellStyle?.borderRightWidth || '0px',
        tableOverflowX,
        spines,
        panelBoxes,
        svgBgFill,
        svgWidthPx: svgRect ? Math.round(svgRect.width) : 0,
        svgHeightPx: svgRect ? Math.round(svgRect.height) : 0,
        svgBottomPx: svgRect ? Math.round(svgRect.bottom) : 0,
        controlsHeightPx: controlsRect ? Math.round(controlsRect.height) : 0,
        footnoteBottomPx: slideFootnote ? Math.round(slideFootnote.bottom) : 0,
        h1Text,
        ghHref,
        yAxisLabels,
        c1Pts,
        c2Pts,
        curvePaths,
        modelRows,
        pointIdxs,
        c1HillN: report?.curves?.[0]?.report?.quad_hill?.hill_n?.value,
        c1SimpleN: report?.curves?.[0]?.report?.simple_hill?.hill_n?.value,
        c2HillN: report?.curves?.[1]?.report?.quad_hill?.hill_n?.value,
        c2SimpleN: report?.curves?.[1]?.report?.simple_hill?.hill_n?.value,
      };
    });

    assert.equal(initialState.editorHidden, true, 'Edit Data drawer must start collapsed');
    assert.equal(initialState.tablesHidden, true, 'Full Tables drawer must start collapsed');
    assert.equal(initialState.methodsHidden, true, 'Methods drawer must start collapsed');
    assert.equal(initialState.exportHidden, true, 'Export dropdown menu must start collapsed');

    assert.equal(initialState.h1Text, 'Saturation-Binding Assay Ligand-Depletion Calculator');
    assert.equal(initialState.ghHref, 'https://github.com/zogentry/saturation-binding-depletion-calculator');
    assert.ok(initialState.punchline.includes('rescues #1 to 1:1 binding'), `Unexpected punchline: ${initialState.punchline}`);
    assert.equal(initialState.takeawayCount, 2, 'Expected 2 concise single-line takeaway rows');
    assert.equal(initialState.diagPills[0].severity, 'clean');
    assert.ok(initialState.diagPills[0].text.includes('True 1:1 Hit — Rescued'));
    assert.equal(initialState.diagPills[1].severity, 'risk');
    assert.ok(initialState.diagPills[1].text.includes('Likely False Positive / Aggregator'));
    assert.notEqual(initialState.diagPills[0].textTransform, 'uppercase', 'Must preserve lowercase n');
    assert.ok(initialState.diagPills[0].text.includes('n '));

    assert.equal(initialState.summaryRowCount, 4, 'Booktabs summary table must have 4 rows');
    assert.equal(initialState.heroRowCount, 1, 'Booktabs summary table must have at most 1 mint hero row');
    assert.equal(initialState.cellBorderLeftWidth, '0px', 'Booktabs table must have no vertical left rules');
    assert.equal(initialState.cellBorderRightWidth, '0px', 'Booktabs table must have no vertical right rules');
    assert.equal(initialState.tableOverflowX, false, 'Summary booktabs table must fit minor column without horizontal scrolling');

    assert.equal(initialState.spines, 4, 'Expected 4 L-frame spines (2 left + 2 bottom)');
    assert.equal(initialState.panelBoxes, 0, 'Frameless slide plots must have 0 grey panel boxes');
    assert.equal(initialState.svgBgFill, 'rgb(255, 255, 255)', 'Light mode SVG canvas must be crisp white');
    assert.ok(initialState.svgWidthPx <= 600, `Expected compact plot width <= 600px, got ${initialState.svgWidthPx}`);
    assert.ok(initialState.svgWidthPx / initialState.svgHeightPx < 1.35, `Expected non-stretched plot aspect ratio < 1.35, got ${(initialState.svgWidthPx / initialState.svgHeightPx).toFixed(2)}`);
    assert.ok(initialState.controlsHeightPx <= 36, `Plot controls must sit cleanly on 1 row, got height ${initialState.controlsHeightPx}px`);
    assert.ok(initialState.svgBottomPx <= 900 && initialState.footnoteBottomPx <= 900, 'Slide must fit above the fold at 1440x900');

    assert.ok(initialState.yAxisLabels.some((t) => t.includes('Binding Response R (a.u.)')));
    assert.equal(initialState.c1Pts, 10);
    assert.equal(initialState.c2Pts, 10);
    assert.equal(initialState.curvePaths, 6);
    assert.equal(initialState.modelRows, 6);
    assert.equal(initialState.pointIdxs.length, 20);
    assert.equal(initialState.pointIdxs[0], '1.1');
    assert.equal(initialState.pointIdxs[19], '2.10');
    assert.ok(initialState.c1SimpleN >= 1.75);
    assert.ok(initialState.c1HillN >= 0.95 && initialState.c1HillN <= 1.08);
    assert.ok(initialState.c2SimpleN >= 1.9);
    assert.ok(initialState.c2HillN >= 1.85);

    // Capture Light Theme above-the-fold slide screenshot
    await page.screenshot({ path: LIGHT_SLIDE_SCREENSHOT, fullPage: false });

    // 1b. Test Signal / Assay Readout selector switching (FP -> NMR -> back to Response a.u.)
    await page.selectOption('#signal-readout-select', 'fp');
    const fpReadoutState = await page.evaluate(() => ({
      slideThRmax: document.getElementById('slide-th-rmax')?.textContent?.trim(),
      slideThRunit: document.getElementById('slide-th-runit')?.textContent?.trim(),
      rawBtn: document.getElementById('y-raw-btn')?.textContent?.trim(),
      normBtn: document.getElementById('y-norm-btn')?.textContent?.trim(),
      thDmax: document.getElementById('th-model-dmax')?.textContent?.trim(),
      thObs: document.getElementById('th-points-obs')?.textContent?.trim(),
      thPred: document.getElementById('th-points-pred')?.textContent?.trim(),
      svgLabels: [...document.querySelectorAll('#plot-stage svg text.nmr-label')].map((n) => n.textContent.trim()),
    }));
    assert.equal(fpReadoutState.slideThRmax, 'ΔmP_max');
    assert.equal(fpReadoutState.slideThRunit, '(mP)');
    assert.equal(fpReadoutState.rawBtn, 'Raw ΔmP');
    assert.equal(fpReadoutState.normBtn, 'Norm. ΔmP');
    assert.equal(fpReadoutState.thDmax, 'ΔmP_max ± SE');
    assert.equal(fpReadoutState.thObs, 'ΔmP_obs');
    assert.equal(fpReadoutState.thPred, 'ΔmP_pred (Q+H)');
    assert.ok(fpReadoutState.svgLabels.some((t) => t.includes('Polarization ΔmP (mP)')));

    await page.selectOption('#signal-readout-select', 'nmr');
    assert.equal(await page.textContent('#th-points-obs'), 'Δδ_obs');
    await page.selectOption('#signal-readout-select', 'au');
    assert.equal(await page.textContent('#th-points-obs'), 'R_obs');

    // 2. Interactive hover tooltip verification
    const svgBox = await page.locator('#plot-stage svg').boundingBox();
    assert.ok(svgBox && svgBox.width > 480);
    await page.mouse.move(svgBox.x + svgBox.width * 0.25, svgBox.y + svgBox.height * 0.35);
    await page.waitForSelector('#plot-tooltip:not(.hidden)');
    const tooltipText = await page.locator('#plot-tooltip').textContent();
    assert.ok(tooltipText.includes('#1.') || tooltipText.includes('#2.'));
    assert.ok(tooltipText.includes('[L]_free (Q+H):'));
    assert.ok(tooltipText.includes('Depletion:'));
    assert.ok(tooltipText.includes('R_obs:'));
    await page.mouse.move(10, 10);

    // 3. Test Protein Conc. Control comparison preset
    await page.click('.preset-btn[data-pair-id="protein-conc-control"]');
    const ptCtrl = await page.evaluate(() => {
      const r = globalThis.__nmrLastReport;
      return {
        kd1: r.curves[0].report.williamson_quad.kd.value,
        kd2: r.curves[1].report.williamson_quad.kd.value,
        simpleKd1: r.curves[0].report.simple_hill.kd.value,
        simpleKd2: r.curves[1].report.simple_hill.kd.value,
        simpleHill1: r.curves[0].report.simple_hill.hill_n.value,
        simpleHill2: r.curves[1].report.simple_hill.hill_n.value,
        punchline: document.getElementById('slide-punchline')?.textContent?.trim() || '',
      };
    });
    assert.ok(Math.abs(ptCtrl.kd1 - 35) < 4);
    assert.ok(Math.abs(ptCtrl.kd2 - 35) < 4);
    assert.ok(ptCtrl.simpleKd2 > ptCtrl.simpleKd1 * 1.4);
    assert.ok(ptCtrl.simpleHill2 > ptCtrl.simpleHill1 + 0.2);
    assert.ok(ptCtrl.punchline.includes('invariant 1:1 K_d'));

    // 4. Open Edit Data drawer -> test segmented #1/#2 editing + mock loader + validation + TSV tab + Compare toggle
    await page.click('.preset-btn[data-pair-id="depletion-vs-aggregation"]');
    await page.click('#toggle-editor-btn');
    assert.equal(await page.isVisible('#editor-drawer'), true);
    await page.click('#curve-tab-2');
    assert.equal(await page.inputValue('#curve-label-input'), 'True Aggregator / False Pos.');
    assert.equal(await page.textContent('#mock-target-hint'), '→ active #2');

    await page.click('.preset-btn[data-preset-id="mock-6"]');
    const afterSingleLoad = await page.evaluate(() => ({
      c1Label: globalThis.__nmrLastReport.curves[0].label,
      c2Label: globalThis.__nmrLastReport.curves[1].label,
      c2Kd: globalThis.__nmrLastReport.curves[1].report.quad_hill.kd.value,
      c2Badge: globalThis.__nmrLastReport.curves[1].report.diagnostic.badge,
    }));
    assert.equal(afterSingleLoad.c1Label, 'True Potent 1:1 Hit');
    assert.equal(afterSingleLoad.c2Label, 'Weak 1:1 Control');
    assert.ok(afterSingleLoad.c2Kd > 180 && afterSingleLoad.c2Kd < 300);
    assert.equal(afterSingleLoad.c2Badge, 'Clean 1:1 Binding (n <= 1.15)');

    await page.fill('#pt-input', '-10');
    await page.click('#fit-now-btn');
    await page.waitForSelector('#validation-error:not(.hidden)');
    const errMsg = await page.textContent('#validation-error');
    assert.ok(errMsg.includes('Curve #2'));

    await page.click('#tab-paste');
    assert.equal(await page.isVisible('#panel-paste'), true);
    await page.click('#tab-separate');
    assert.equal(await page.isVisible('#panel-separate'), true);

    await page.click('.preset-btn[data-pair-id="depletion-vs-aggregation"]');
    assert.equal(await page.isHidden('#validation-error'), true);

    await page.uncheck('#compare-mode-toggle');
    const singleMode = await page.evaluate(() => ({
      summaryRows: document.querySelectorAll('#slide-summary-table tbody tr').length,
      modelRows: document.querySelectorAll('#model-table tbody tr').length,
      pointRows: document.querySelectorAll('#points-table tbody tr').length,
      tab2Disabled: document.getElementById('curve-tab-2').disabled,
    }));
    assert.equal(singleMode.summaryRows, 3);
    assert.equal(singleMode.modelRows, 3);
    assert.equal(singleMode.pointRows, 10);
    assert.equal(singleMode.tab2Disabled, true);

    await page.check('#compare-mode-toggle');
    assert.equal(await page.locator('#slide-summary-table tbody tr').count(), 4);

    // 5. Open Full Tables drawer -> test filters & sort -> capture expanded full-page screenshot
    await page.click('#toggle-tables-btn');
    assert.equal(await page.isVisible('#tables-drawer'), true);
    await page.screenshot({ path: EXPANDED_SCREENSHOT, fullPage: true });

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

    // Collapse editor and tables drawers back to clean slide
    await page.click('#toggle-editor-btn');
    await page.click('#toggle-tables-btn');
    assert.equal(await page.isHidden('#editor-drawer'), true);
    assert.equal(await page.isHidden('#tables-drawer'), true);

    // 6. Test Methods drawer
    await page.click('#methods-toggle');
    assert.equal(await page.isVisible('#methods-drawer'), true);
    const methodsText = await page.textContent('#methods-drawer');
    assert.ok(methodsText.includes('Morrison (1969)'));
    assert.ok(methodsText.includes('Williamson (2013)'));
    await page.click('#methods-toggle');
    assert.equal(await page.isHidden('#methods-drawer'), true);

    // 7. Test Normalized R / R_max + Log10 X + Dark Theme and capture dark slide screenshot
    await page.click('#y-norm-btn');
    await page.click('#scale-log-btn');
    await page.click('#theme-toggle');

    const darkNormLogState = await page.evaluate(() => {
      const theme = document.documentElement.getAttribute('data-theme');
      const labels = [...document.querySelectorAll('#plot-stage svg text')].map((n) => n.textContent.trim());
      return {
        theme,
        hasNormYAxis: labels.some((t) => t.includes('Normalized R / R_max')),
        hasBreakMark: labels.includes('//'),
      };
    });
    assert.equal(darkNormLogState.theme, 'dark');
    assert.equal(darkNormLogState.hasNormYAxis, true);
    assert.equal(darkNormLogState.hasBreakMark, true);

    await page.screenshot({ path: DARK_SLIDE_SCREENSHOT, fullPage: false });

    // 8. Test Export dropdown menu items (SVG, PNG, CSV, JSON, Markdown)
    await page.click('#export-menu-btn');
    assert.equal(await page.isVisible('#export-menu'), true);
    await page.click('#export-svg-btn');
    assert.equal(await page.isHidden('#export-menu'), true);

    await page.click('#export-menu-btn');
    await page.click('#export-csv-btn');

    await page.click('#export-menu-btn');
    await page.click('#export-json-btn');

    await page.click('#export-menu-btn');
    await page.click('#copy-md-btn');

    await page.click('#export-menu-btn');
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

    assert.ok(exportsCheck.svg.startsWith('<?xml version="1.0"'));
    assert.ok(!exportsCheck.svg.includes('data-interactive="true"'));
    assert.ok(!exportsCheck.svg.includes('class="nmr-panel"'));
    assert.ok(exportsCheck.svg.includes('Quad+Hill (exact)'), 'Exported SVG must reveal export-only model key');
    assert.ok(exportsCheck.svg.includes('viewBox="0 -20 580 492"'), 'Exported SVG must expand viewBox for export key');
    assert.ok(exportsCheck.csv.includes('1.1,1,') && exportsCheck.csv.includes('2.1,2,'));
    const parsedJson = JSON.parse(exportsCheck.json);
    assert.equal(parsedJson.curves.length, 2);
    assert.ok(parsedJson.comparison && Number.isFinite(parsedJson.comparison.kd_ratio_2_over_1));
    assert.ok(exportsCheck.md.includes('## Saturation-Binding Assay Ligand-Depletion Fit Summary'));
    assert.ok(
      exportsCheck.md.includes('#1 True Potent 1:1 Hit') &&
        exportsCheck.md.includes('#2 True Aggregator / False Pos.'),
    );

    assert.deepEqual(consoleErrors, [], `Unexpected console errors: ${consoleErrors.join('; ')}`);
    assert.deepEqual(pageErrors, [], `Unexpected page errors: ${pageErrors.join('; ')}`);
    assert.deepEqual(externalRequests, [], `Offline bundle made external requests: ${externalRequests.join(', ')}`);

    console.log(
      `UI E2E PASSED (v1.2.1 TerraBind-Mint compact golden-ratio slide, progressive disclosure, exports, 0 errors)\n` +
        `Screenshots:\n  - ${LIGHT_SLIDE_SCREENSHOT}\n  - ${DARK_SLIDE_SCREENSHOT}\n  - ${EXPANDED_SCREENSHOT}`,
    );
  } finally {
    await browser.close();
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
