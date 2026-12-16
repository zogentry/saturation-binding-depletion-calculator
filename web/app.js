import { exportPng300Dpi, renderInteractivePlot, serializeStandaloneSvg } from './plot.js';

let wasmApi = null;

async function initWasmEngine() {
  if (wasmApi) return wasmApi;

  if (globalThis.__NMR_WASM_EMBEDDED__) {
    const mod = globalThis.__NMR_WASM_EMBEDDED__;
    const b64 = globalThis.__NMR_WASM_BYTES_B64__;
    const binStr = atob(b64);
    const rawBytes = new Uint8Array(binStr.length);
    for (let i = 0; i < binStr.length; i += 1) {
      rawBytes[i] = binStr.charCodeAt(i);
    }

    let wasmBytes = rawBytes;
    if (globalThis.__NMR_WASM_GZIP__ && typeof DecompressionStream !== 'undefined') {
      const ds = new DecompressionStream('gzip');
      const stream = new Blob([rawBytes]).stream().pipeThrough(ds);
      const buf = await new Response(stream).arrayBuffer();
      wasmBytes = new Uint8Array(buf);
    }

    mod.initSync({ module: wasmBytes });
    wasmApi = mod;
    return wasmApi;
  }

  const mod = await import('../.engine/nmr-wasm/nmr_wasm.js');
  await mod.default();
  wasmApi = mod;
  return wasmApi;
}

function fmtSig(value, digits = 3) {
  if (value === null || value === undefined || !Number.isFinite(value)) return '—';
  if (value === 0) return '0';
  const abs = Math.abs(value);
  if (abs >= 100000 || abs < 0.001) {
    return value.toExponential(Math.max(0, digits - 1));
  }
  const order = Math.floor(Math.log10(abs));
  const shift = digits - 1 - order;
  const factor = 10 ** shift;
  const rounded = Math.round(value * factor) / factor;
  const decimals = Math.max(0, shift);
  const str = rounded.toFixed(decimals);
  return str.includes('.') ? str.replace(/\.?0+$/, '') : str;
}

function fmtEstimate(est, digits = 3, seDigits = 2) {
  if (!est || !Number.isFinite(est.value)) return '—';
  if (est.std_error === null || est.std_error === undefined || !Number.isFinite(est.std_error)) {
    return fmtSig(est.value, digits);
  }
  return `${fmtSig(est.value, digits)} ± ${fmtSig(est.std_error, seDigits)}`;
}

function fmtCI(est, unit = '', digits = 3) {
  if (!est || est.ci95_low === null || est.ci95_high === null) return '95% CI: fixed / n/a';
  const suffix = unit ? ` ${unit}` : '';
  return `95% CI: [${fmtSig(est.ci95_low, digits)}, ${fmtSig(est.ci95_high, digits)}]${suffix}`;
}

function parseNumberList(text) {
  const cleaned = text.trim();
  if (!cleaned) return [];
  const tokens = cleaned.split(/[\s,;]+/).filter(Boolean);
  return tokens.map((tok, idx) => {
    const val = Number(tok);
    if (!Number.isFinite(val)) {
      throw new Error(`Non-numeric token "${tok}" at position ${idx + 1}.`);
    }
    return val;
  });
}

const SIGNAL_READOUTS = {
  au: {
    id: 'au',
    label: 'Response (a.u.)',
    symbol: 'R',
    maxSymbol: 'R_max',
    deltaMaxLabel: 'ΔR_max',
    unit: 'a.u.',
    inputLabel: 'Response R (a.u.)',
    rawBtnLabel: 'Raw Signal',
    normBtnLabel: 'Normalized R / R_max',
    obsLabel: 'R_obs',
    predLabel: 'R_pred (Q+H)',
    yAxisRaw: 'Binding Response R (a.u.)',
    yAxisNorm: 'Normalized R / R_max',
  },
  nmr: {
    id: 'nmr',
    label: 'Δδ (ppm) — NMR CSP',
    symbol: 'Δδ',
    maxSymbol: 'Δδ_max',
    deltaMaxLabel: 'Δ(Δδ_max)',
    unit: 'ppm',
    inputLabel: 'Δδ (ppm)',
    rawBtnLabel: 'Raw Δδ (ppm)',
    normBtnLabel: 'Normalized Δδ / Δδ_max',
    obsLabel: 'Δδ_obs',
    predLabel: 'Δδ_pred (Q+H)',
    yAxisRaw: 'CSP Response Δδ (ppm)',
    yAxisNorm: 'Normalized Δδ / Δδ_max',
  },
  fp: {
    id: 'fp',
    label: 'ΔmP — FP / Anisotropy',
    symbol: 'ΔmP',
    maxSymbol: 'ΔmP_max',
    deltaMaxLabel: 'Δ(ΔmP_max)',
    unit: 'mP',
    inputLabel: 'ΔmP (mP)',
    rawBtnLabel: 'Raw ΔmP',
    normBtnLabel: 'Normalized ΔmP / ΔmP_max',
    obsLabel: 'ΔmP_obs',
    predLabel: 'ΔmP_pred (Q+H)',
    yAxisRaw: 'Polarization ΔmP (mP)',
    yAxisNorm: 'Normalized ΔmP / ΔmP_max',
  },
  mst: {
    id: 'mst',
    label: 'ΔFnorm (‰) — MST',
    symbol: 'ΔFnorm',
    maxSymbol: 'ΔFnorm_max',
    deltaMaxLabel: 'Δ(ΔFnorm_max)',
    unit: '‰',
    inputLabel: 'ΔFnorm (‰)',
    rawBtnLabel: 'Raw ΔFnorm',
    normBtnLabel: 'Normalized ΔFnorm / ΔFnorm_max',
    obsLabel: 'ΔFnorm_obs',
    predLabel: 'ΔFnorm_pred (Q+H)',
    yAxisRaw: 'MST ΔFnorm (‰)',
    yAxisNorm: 'Normalized ΔFnorm / ΔFnorm_max',
  },
  spr: {
    id: 'spr',
    label: 'RU — SPR / BLI',
    symbol: 'RU',
    maxSymbol: 'R_max',
    deltaMaxLabel: 'ΔR_max',
    unit: 'RU',
    inputLabel: 'Response (RU)',
    rawBtnLabel: 'Raw RU',
    normBtnLabel: 'Normalized R / R_max',
    obsLabel: 'RU_obs',
    predLabel: 'RU_pred (Q+H)',
    yAxisRaw: 'SPR / BLI Response (RU)',
    yAxisNorm: 'Normalized R / R_max',
  },
  rfu: {
    id: 'rfu',
    label: 'RFU — Fluorescence',
    symbol: 'RFU',
    maxSymbol: 'F_max',
    deltaMaxLabel: 'ΔF_max',
    unit: 'RFU',
    inputLabel: 'Fluorescence (RFU)',
    rawBtnLabel: 'Raw RFU',
    normBtnLabel: 'Normalized F / F_max',
    obsLabel: 'RFU_obs',
    predLabel: 'RFU_pred (Q+H)',
    yAxisRaw: 'Fluorescence (RFU)',
    yAxisNorm: 'Normalized F / F_max',
  },
};

function getSignalReadout(id) {
  return SIGNAL_READOUTS[id] || SIGNAL_READOUTS.au;
}

function parseTwoColumnText(text) {
  const lines = text.split(/\r?\n/);
  const concs = [];
  const shifts = [];
  let sawNumericRow = false;

  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i].trim();
    if (!line || line.startsWith('#')) continue;
    let parts;
    if (line.includes('\t')) {
      parts = line.split('\t').map((s) => s.trim()).filter(Boolean);
    } else if (line.includes(',')) {
      parts = line.split(',').map((s) => s.trim()).filter(Boolean);
    } else if (line.includes(';')) {
      parts = line.split(';').map((s) => s.trim()).filter(Boolean);
    } else {
      parts = line.split(/\s+/).filter(Boolean);
    }

    if (parts.length < 2) {
      throw new Error(`Line ${i + 1}: expected 2 columns ([L]_t and signal), found ${parts.length}.`);
    }

    const c = Number(parts[0]);
    const s = Number(parts[1]);
    if (Number.isFinite(c) && Number.isFinite(s)) {
      sawNumericRow = true;
      concs.push(c);
      shifts.push(s);
    } else if (!sawNumericRow) {
      continue;
    } else {
      throw new Error(`Line ${i + 1}: invalid numbers "${parts[0]}" and "${parts[1]}".`);
    }
  }

  return { concs, shifts };
}

function triggerDownload(content, filename, mimeType) {
  const blob = new Blob([content], { type: mimeType });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function escapeHtml(str) {
  return String(str)
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;');
}

function buildCsvExport(comparisonReport, readout) {
  const sig = readout || SIGNAL_READOUTS.au;
  const header = [
    `# Saturation-Binding Assay Ligand-Depletion Comparison Report (schema v${comparisonReport.schema_version})`,
    `# Signal Readout: ${sig.label}`,
  ];
  for (const c of comparisonReport.curves) {
    const r = c.report;
    header.push(
      `# Curve #${c.index} (${c.label}): [P]_t=${r.protein_conc} ${r.unit}, Quad+Hill Kd=${r.quad_hill.kd.value} ${r.unit}, n=${r.quad_hill.hill_n.value}, ${sig.maxSymbol}=${r.quad_hill.dmax.value} ${sig.unit}, R2=${r.quad_hill.r_squared}, Diagnostic=${r.diagnostic.badge}`,
    );
  }
  if (comparisonReport.comparison) {
    const m = comparisonReport.comparison;
    header.push(
      `# Comparison (#2 vs #1): kd_ratio=${m.kd_ratio_2_over_1}, delta_kd=${m.delta_kd}, delta_hill_n=${m.delta_hill_n}, delta_rmax=${m.delta_dmax} ${sig.unit}, same_unit=${m.same_unit}`,
    );
  }
  header.push(
    'point_index,curve_index,curve_label,conc_unit,signal_unit,Lt,signal_obs,Lfree_quad_hill,depletion_pct,occupancy_theta,signal_pred_quad_hill,residual_quad_hill,residual_quad_n1,residual_simple_hill',
  );

  const rows = [];
  for (const c of comparisonReport.curves) {
    const r = c.report;
    const safeLabel = `"${c.label.replaceAll('"', '""')}"`;
    for (let i = 0; i < r.n_points; i += 1) {
      const qh = r.quad_hill.points[i];
      const q = r.williamson_quad.points[i];
      const h = r.simple_hill.points[i];
      rows.push(
        [
          `${c.index}.${qh.index + 1}`,
          c.index,
          safeLabel,
          r.unit,
          sig.unit,
          qh.ligand_total,
          qh.delta_obs,
          qh.ligand_free.toFixed(6),
          qh.depletion_pct.toFixed(3),
          qh.occupancy_theta.toFixed(6),
          qh.delta_pred.toFixed(6),
          qh.residual.toFixed(6),
          q.residual.toFixed(6),
          h.residual.toFixed(6),
        ].join(','),
      );
    }
  }
  return `${header.join('\n')}\n${rows.join('\n')}\n`;
}

function buildMarkdownSummary(comparisonReport, readout) {
  const sig = readout || SIGNAL_READOUTS.au;
  const lines = [
    '## Saturation-Binding Assay Ligand-Depletion Fit Summary',
    '',
    `- **Signal / Assay Readout:** ${sig.label}`,
  ];
  for (const c of comparisonReport.curves) {
    const r = c.report;
    lines.push(
      `- **#${c.index} ${c.label}** (\`[P]_t = ${fmtSig(r.protein_conc, 4)} ${r.unit}\`, N = ${r.n_points}): **${r.diagnostic.badge}** — K_d = ${fmtEstimate(r.quad_hill.kd, 3, 2)} ${r.unit}, n_corr = ${r.quad_hill.hill_n.value.toFixed(2)} (Simple Hill n = ${r.simple_hill.hill_n.value.toFixed(2)})`,
    );
  }
  if (comparisonReport.comparison) {
    const m = comparisonReport.comparison;
    const kdPart = m.same_unit
      ? `K_d(#2/#1) = ${m.kd_ratio_2_over_1.toFixed(2)}×, ΔK_d = ${m.delta_kd >= 0 ? '+' : ''}${fmtSig(m.delta_kd, 3)} ${m.unit_1}`
      : `units differ (${m.unit_1} vs ${m.unit_2})`;
    lines.push(
      `- **Comparison (#2 vs #1):** ${kdPart}, Δn = ${m.delta_hill_n >= 0 ? '+' : ''}${m.delta_hill_n.toFixed(2)}, ${sig.deltaMaxLabel} = ${m.delta_dmax >= 0 ? '+' : ''}${m.delta_dmax.toFixed(4)} ${sig.unit}`,
    );
  }
  lines.push(
    '',
    `| Curve | Model | ${sig.maxSymbol} (${sig.unit}) | K_d | Hill n | RMSE | R² | AICc | ΔAICc |`,
    '| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |',
  );
  for (const c of comparisonReport.curves) {
    const r = c.report;
    for (const m of [r.simple_hill, r.williamson_quad, r.quad_hill]) {
      lines.push(
        `| #${c.index} ${c.label} | ${m.label} | ${fmtEstimate(m.dmax, 4, 2)} | ${fmtEstimate(m.kd, 3, 2)} ${r.unit} | ${fmtEstimate(m.hill_n, 3, 2)} | ${m.rmse.toFixed(5)} | ${m.r_squared.toFixed(5)} | ${m.aicc !== null ? m.aicc.toFixed(2) : '—'} | ${m.delta_aicc !== null ? m.delta_aicc.toFixed(2) : '—'} |`,
      );
    }
  }
  return lines.join('\n');
}

function makeEmptyCurveDraft(index) {
  return {
    index,
    label: `Curve ${index}`,
    pt: '50',
    unit: 'µM',
    inputMode: 'separate',
    concsText: '',
    shiftsText: '',
    pasteText: '',
    pointCount: 0,
    error: null,
  };
}

async function boot() {
  const state = {
    presets: [],
    comparisonPresets: [],
    activePairId: 'depletion-vs-aggregation',
    signalReadoutId: 'au',
    compareEnabled: true,
    activeCurveTab: 1, // 1 | 2
    drafts: {
      1: makeEmptyCurveDraft(1),
      2: makeEmptyCurveDraft(2),
    },
    logX: false,
    normalized: false,
    showHill: true,
    showQuad: true,
    showQuadHill: true,
    pointsFilter: 'all', // 'all' | '1' | '2'
    sortByConc: false,
    comparisonReport: null,
    comparisonCurves: null,
    svgEl: null,
  };

  const els = {
    themeToggle: document.getElementById('theme-toggle'),
    toggleEditorBtn: document.getElementById('toggle-editor-btn'),
    editorDrawer: document.getElementById('editor-drawer'),
    openEditorInlineBtn: document.getElementById('open-editor-inline-btn'),
    toggleTablesBtn: document.getElementById('toggle-tables-btn'),
    tablesDrawer: document.getElementById('tables-drawer'),
    methodsToggle: document.getElementById('methods-toggle'),
    methodsDrawer: document.getElementById('methods-drawer'),
    exportMenuBtn: document.getElementById('export-menu-btn'),
    exportMenu: document.getElementById('export-menu'),
    comparisonPresetList: document.getElementById('comparison-preset-list'),
    presetList: document.getElementById('preset-list'),
    mockTargetHint: document.getElementById('mock-target-hint'),
    compareModeToggle: document.getElementById('compare-mode-toggle'),
    signalReadoutSelect: document.getElementById('signal-readout-select'),
    curveTab1: document.getElementById('curve-tab-1'),
    curveTab2: document.getElementById('curve-tab-2'),
    pointCountBadge: document.getElementById('point-count-badge'),
    curveLabelInput: document.getElementById('curve-label-input'),
    ptInput: document.getElementById('pt-input'),
    unitSelect: document.getElementById('unit-select'),
    tabSeparate: document.getElementById('tab-separate'),
    tabPaste: document.getElementById('tab-paste'),
    panelSeparate: document.getElementById('panel-separate'),
    panelPaste: document.getElementById('panel-paste'),
    concsInput: document.getElementById('concs-input'),
    shiftsInput: document.getElementById('shifts-input'),
    shiftsInputLabel: document.getElementById('shifts-input-label'),
    pasteInput: document.getElementById('paste-input'),
    pasteInputLabel: document.getElementById('paste-input-label'),
    dropzone: document.getElementById('file-dropzone'),
    fileInput: document.getElementById('file-input'),
    validationError: document.getElementById('validation-error'),
    fitNowBtn: document.getElementById('fit-now-btn'),
    slidePunchline: document.getElementById('slide-punchline'),
    slideTakeaways: document.getElementById('slide-takeaways'),
    slideSummaryTableBody: document.querySelector('#slide-summary-table tbody'),
    slideThRmax: document.getElementById('slide-th-rmax'),
    slideThRunit: document.getElementById('slide-th-runit'),
    slideThKdunit: document.getElementById('slide-th-kdunit'),
    slideFootnote: document.getElementById('slide-footnote'),
    scaleLinearBtn: document.getElementById('scale-linear-btn'),
    scaleLogBtn: document.getElementById('scale-log-btn'),
    yRawBtn: document.getElementById('y-raw-btn'),
    yNormBtn: document.getElementById('y-norm-btn'),
    toggleHill: document.getElementById('toggle-hill'),
    toggleQuad: document.getElementById('toggle-quad'),
    toggleQuadHill: document.getElementById('toggle-quad-hill'),
    exportSvgBtn: document.getElementById('export-svg-btn'),
    exportPngBtn: document.getElementById('export-png-btn'),
    plotStage: document.getElementById('plot-stage'),
    plotTooltip: document.getElementById('plot-tooltip'),
    thModelDmax: document.getElementById('th-model-dmax'),
    thPointsObs: document.getElementById('th-points-obs'),
    thPointsPred: document.getElementById('th-points-pred'),
    modelTableBody: document.querySelector('#model-table tbody'),
    pointsTableBody: document.querySelector('#points-table tbody'),
    filterAllBtn: document.getElementById('filter-all-btn'),
    filterC1Btn: document.getElementById('filter-c1-btn'),
    filterC2Btn: document.getElementById('filter-c2-btn'),
    sortInputBtn: document.getElementById('sort-input-btn'),
    sortConcBtn: document.getElementById('sort-conc-btn'),
    exportCsvBtn: document.getElementById('export-csv-btn'),
    exportJsonBtn: document.getElementById('export-json-btn'),
    copyMdBtn: document.getElementById('copy-md-btn'),
    copyStatus: document.getElementById('copy-status'),
  };

  function currentReadout() {
    return getSignalReadout(state.signalReadoutId);
  }

  function applySignalReadoutUI(readout) {
    const sig = readout || currentReadout();
    if (els.shiftsInputLabel) els.shiftsInputLabel.textContent = sig.inputLabel;
    if (els.pasteInputLabel) {
      els.pasteInputLabel.textContent = `Paste 2 columns ([L]_t & ${sig.inputLabel} from Excel / CSV / TSV)`;
    }
    if (els.yRawBtn) els.yRawBtn.textContent = sig.rawBtnLabel;
    if (els.yNormBtn) els.yNormBtn.textContent = sig.normBtnLabel;
    if (els.thModelDmax) els.thModelDmax.textContent = `${sig.maxSymbol} ± SE`;
    if (els.thPointsObs) els.thPointsObs.textContent = sig.obsLabel;
    if (els.thPointsPred) els.thPointsPred.textContent = sig.predLabel;
    if (els.slideThRmax) els.slideThRmax.textContent = sig.maxSymbol;
    if (els.slideThRunit) {
      els.slideThRunit.textContent = sig.unit ? `(${sig.unit})` : '(signal)';
    }
  }

  function applyTheme(theme) {
    document.documentElement.setAttribute('data-theme', theme);
    els.themeToggle.textContent = theme === 'dark' ? 'Light Theme' : 'Dark Theme';
    try {
      localStorage.setItem('satbind-calculator-theme', theme);
    } catch {
      // ignore storage errors
    }
    if (state.comparisonReport && state.comparisonCurves) {
      redrawPlot();
    }
  }

  try {
    const savedTheme =
      localStorage.getItem('satbind-calculator-theme') ||
      localStorage.getItem('nmr-csp-fitter-theme');
    if (savedTheme === 'dark' || savedTheme === 'light') {
      applyTheme(savedTheme);
    }
  } catch {
    // ignore storage errors
  }

  els.themeToggle.addEventListener('click', () => {
    const current = document.documentElement.getAttribute('data-theme') || 'light';
    applyTheme(current === 'dark' ? 'light' : 'dark');
  });

  function setDrawerOpen(drawerEl, toggleBtn, open) {
    if (!drawerEl) return;
    drawerEl.classList.toggle('hidden', !open);
    if (toggleBtn) {
      toggleBtn.setAttribute('aria-expanded', String(open));
      toggleBtn.classList.toggle('active', open);
    }
  }

  function setExportMenuOpen(open) {
    if (!els.exportMenu || !els.exportMenuBtn) return;
    els.exportMenu.classList.toggle('hidden', !open);
    els.exportMenuBtn.setAttribute('aria-expanded', String(open));
  }

  els.methodsToggle?.addEventListener('click', () => {
    const isHidden = els.methodsDrawer.classList.contains('hidden');
    setDrawerOpen(els.methodsDrawer, els.methodsToggle, isHidden);
  });

  els.toggleEditorBtn?.addEventListener('click', () => {
    const isHidden = els.editorDrawer.classList.contains('hidden');
    setDrawerOpen(els.editorDrawer, els.toggleEditorBtn, isHidden);
  });

  els.openEditorInlineBtn?.addEventListener('click', () => {
    setDrawerOpen(els.editorDrawer, els.toggleEditorBtn, true);
    els.editorDrawer.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
  });

  els.toggleTablesBtn?.addEventListener('click', () => {
    const isHidden = els.tablesDrawer.classList.contains('hidden');
    setDrawerOpen(els.tablesDrawer, els.toggleTablesBtn, isHidden);
  });

  els.exportMenuBtn?.addEventListener('click', (ev) => {
    ev.stopPropagation();
    const isHidden = els.exportMenu.classList.contains('hidden');
    setExportMenuOpen(isHidden);
  });

  document.addEventListener('click', (ev) => {
    if (!els.exportMenu || els.exportMenu.classList.contains('hidden')) return;
    if (!els.exportMenu.contains(ev.target) && ev.target !== els.exportMenuBtn) {
      setExportMenuOpen(false);
    }
  });

  document.addEventListener('keydown', (ev) => {
    if (ev.key === 'Escape') {
      setExportMenuOpen(false);
    }
  });


  function setErrorBanner(message) {
    if (!message) {
      els.validationError.textContent = '';
      els.validationError.classList.add('hidden');
      return;
    }
    setDrawerOpen(els.editorDrawer, els.toggleEditorBtn, true);
    els.validationError.textContent = message;
    els.validationError.classList.remove('hidden');
  }

  function applyInputModeUI(mode) {
    const isSep = mode === 'separate';
    els.tabSeparate.classList.toggle('active', isSep);
    els.tabSeparate.setAttribute('aria-selected', String(isSep));
    els.tabPaste.classList.toggle('active', !isSep);
    els.tabPaste.setAttribute('aria-selected', String(!isSep));
    els.panelSeparate.classList.toggle('hidden', !isSep);
    els.panelPaste.classList.toggle('hidden', isSep);
  }

  function saveEditorToDraft(idx) {
    const draft = state.drafts[idx];
    draft.label = els.curveLabelInput.value;
    draft.pt = els.ptInput.value;
    draft.unit = els.unitSelect.value || 'µM';
    draft.concsText = els.concsInput.value;
    draft.shiftsText = els.shiftsInput.value;
    draft.pasteText = els.pasteInput.value;
  }

  function hydrateEditorFromDraft(idx) {
    const draft = state.drafts[idx];
    els.curveLabelInput.value = draft.label;
    els.ptInput.value = draft.pt;
    els.unitSelect.value = draft.unit || 'µM';
    els.concsInput.value = draft.concsText;
    els.shiftsInput.value = draft.shiftsText;
    els.pasteInput.value = draft.pasteText;
    applyInputModeUI(draft.inputMode);
    els.pointCountBadge.textContent = `${draft.pointCount} pts`;
    els.mockTargetHint.textContent = `→ active #${idx}`;
    setErrorBanner(draft.error);
  }

  function updateCurveTabUI() {
    const is1 = state.activeCurveTab === 1;
    els.curveTab1.classList.toggle('active', is1);
    els.curveTab1.setAttribute('aria-selected', String(is1));
    els.curveTab2.classList.toggle('active', !is1);
    els.curveTab2.setAttribute('aria-selected', String(!is1));
    els.curveTab2.disabled = !state.compareEnabled;

    // Also update points filter availability
    els.filterC2Btn.disabled = !state.compareEnabled;
    if (!state.compareEnabled && state.pointsFilter === '2') {
      setPointsFilter('all');
    }
  }

  function switchCurveTab(nextIdx) {
    if (nextIdx === 2 && !state.compareEnabled) return;
    if (nextIdx === state.activeCurveTab) return;
    saveEditorToDraft(state.activeCurveTab);
    state.activeCurveTab = nextIdx;
    updateCurveTabUI();
    hydrateEditorFromDraft(nextIdx);
  }

  function populateDraftFromPreset(idx, preset) {
    const draft = state.drafts[idx];
    draft.label = preset.name;
    draft.pt = String(preset.protein_conc_um);
    draft.unit = preset.unit || 'µM';
    draft.concsText = preset.ligand_concs_um.join(', ');
    draft.shiftsText = preset.delta_shifts.join(', ');
    draft.pasteText = preset.ligand_concs_um
      .map((c, i) => `${c}\t${preset.delta_shifts[i]}`)
      .join('\n');
    draft.pointCount = preset.ligand_concs_um.length;
    draft.error = null;
  }

  function parseDraftToIndexedInput(idx) {
    const draft = state.drafts[idx];
    const label = draft.label.trim() || `Curve ${idx}`;
    const ptRaw = String(draft.pt).trim();
    const pt = ptRaw === '' ? NaN : Number(ptRaw);
    if (!Number.isFinite(pt) || pt <= 0) {
      throw new Error(`Curve #${idx}: [P]_t must be a finite number > 0.`);
    }
    const unit = draft.unit || 'µM';

    let concs;
    let shifts;
    if (draft.inputMode === 'paste') {
      ({ concs, shifts } = parseTwoColumnText(draft.pasteText));
      draft.concsText = concs.join(', ');
      draft.shiftsText = shifts.join(', ');
      if (idx === state.activeCurveTab) {
        els.concsInput.value = draft.concsText;
        els.shiftsInput.value = draft.shiftsText;
      }
    } else {
      concs = parseNumberList(draft.concsText);
      shifts = parseNumberList(draft.shiftsText);
      if (concs.length === shifts.length && concs.length > 0) {
        draft.pasteText = concs.map((c, i) => `${c}\t${shifts[i]}`).join('\n');
        if (idx === state.activeCurveTab) {
          els.pasteInput.value = draft.pasteText;
        }
      }
    }

    draft.pointCount = concs.length;
    if (idx === state.activeCurveTab) {
      els.pointCountBadge.textContent = `${concs.length} pts`;
    }

    return {
      index: idx,
      label,
      input: {
        protein_conc_um: pt,
        ligand_concs_um: concs,
        delta_shifts: shifts,
        unit,
      },
    };
  }

  function redrawPlot() {
    if (!state.comparisonReport || !state.comparisonCurves) return;
    state.svgEl = renderInteractivePlot({
      container: els.plotStage,
      tooltipEl: els.plotTooltip,
      comparisonReport: state.comparisonReport,
      comparisonCurves: state.comparisonCurves,
      signalReadout: currentReadout(),
      logX: state.logX,
      normalized: state.normalized,
      showHill: state.showHill,
      showQuad: state.showQuad,
      showQuadHill: state.showQuadHill,
    });
  }

  function buildSlidePunchline(cmpReport) {
    const curves = cmpReport.curves;
    if (curves.length === 2) {
      const [c1, c2] = curves;
      const r1 = c1.report;
      const r2 = c2.report;
      const m = cmpReport.comparison;
      if (
        r1.diagnostic.severity === 'clean' &&
        r1.diagnostic.badge.includes('Rescued') &&
        r2.diagnostic.severity === 'risk'
      ) {
        return `#1 (${c1.label}) rescues to true 1:1 stoichiometry (K_d = ${fmtSig(r1.quad_hill.kd.value, 3)} ${r1.unit}, n_corr = ${r1.quad_hill.hill_n.value.toFixed(2)}); #2 remains steep (n_corr = ${r2.quad_hill.hill_n.value.toFixed(2)}).`;
      }
      if (
        m &&
        m.same_unit &&
        Math.abs(m.kd_ratio_2_over_1 - 1) <= 0.35 &&
        r1.diagnostic.severity === 'clean' &&
        r2.diagnostic.severity === 'clean'
      ) {
        return `Exact mass balance recovers invariant 1:1 K_d across [P]_t (${fmtSig(r1.quad_hill.kd.value, 3)} vs ${fmtSig(r2.quad_hill.kd.value, 3)} ${r1.unit}), removing Simple Hill shift.`;
      }
      if (m && m.same_unit && m.kd_ratio_2_over_1 >= 2.0) {
        return `#1 binds ${m.kd_ratio_2_over_1.toFixed(1)}× tighter than #2 (K_d = ${fmtSig(r1.quad_hill.kd.value, 3)} vs ${fmtSig(r2.quad_hill.kd.value, 3)} ${r1.unit}).`;
      }
      return `#1 (${r1.diagnostic.badge}) vs #2 (${r2.diagnostic.badge}) resolved across exact 1:1 depletion & Hill models.`;
    }
    const c1 = curves[0];
    const r1 = c1.report;
    return `${c1.label}: ${r1.diagnostic.badge} — Quad+Hill K_d = ${fmtSig(r1.quad_hill.kd.value, 3)} ${r1.unit} (n_corr = ${r1.quad_hill.hill_n.value.toFixed(2)}).`;
  }

  function renderSlideSummary(cmpReport) {
    const curves = cmpReport.curves;

    if (els.slidePunchline) {
      els.slidePunchline.textContent = buildSlidePunchline(cmpReport);
    }

    if (els.slideTakeaways) {
      els.slideTakeaways.innerHTML = '';
      for (const entry of curves) {
        const r = entry.report;
        const qh = r.quad_hill;
        const h = r.simple_hill;
        const diag = r.diagnostic;
        const li = document.createElement('li');
        li.className = 'takeaway-item';
        li.innerHTML = `
          <span class="takeaway-dash">—</span>
          <div class="takeaway-body">
            <span><strong>#${entry.index} ${escapeHtml(entry.label)}</strong>: Simple <span class="nowrap">n = ${h.hill_n.value.toFixed(2)}</span> → <span class="nowrap">n_corr = ${qh.hill_n.value.toFixed(2)}</span> <span class="nowrap">([P]_t/K_d = ${qh.pt_over_kd.toFixed(2)}, ${r.max_depletion_pct.toFixed(0)}% dep.)</span></span>
            <span class="diag-pill" data-severity="${diag.severity}">${escapeHtml(diag.badge)}</span>
          </div>
        `;
        els.slideTakeaways.appendChild(li);
      }
    }

    if (els.slideSummaryTableBody) {
      const units = [...new Set(curves.map((c) => c.report.unit))];
      const sameUnit = units.length === 1;
      if (els.slideThKdunit) {
        els.slideThKdunit.textContent = sameUnit ? `(${units[0]})` : '(conc.)';
      }

      const summaryRows = [];
      if (curves.length === 2) {
        const [c1, c2] = curves;
        const heroCurveIndex =
          c2.report.diagnostic.severity === 'clean' && c1.report.diagnostic.severity !== 'clean'
            ? c2.index
            : c1.index;
        for (const entry of [c1, c2]) {
          const r = entry.report;
          summaryRows.push({
            curveIndex: entry.index,
            unit: r.unit,
            rowLabel: `#${entry.index} Simple Hill`,
            model: r.simple_hill,
            isHero: false,
            isComparator: entry.index === 2,
          });
          summaryRows.push({
            curveIndex: entry.index,
            unit: r.unit,
            rowLabel: `#${entry.index} Quad+Hill`,
            model: r.quad_hill,
            isHero: entry.index === heroCurveIndex,
            isComparator: entry.index === 2,
          });
        }
      } else {
        const c1 = curves[0];
        const r = c1.report;
        for (const model of [r.simple_hill, r.williamson_quad, r.quad_hill]) {
          summaryRows.push({
            curveIndex: c1.index,
            unit: r.unit,
            rowLabel: `#1 ${model.label}`,
            model,
            isHero: model.model === r.best_model,
            isComparator: false,
          });
        }
      }

      const bestR2 = Math.max(...summaryRows.map((x) => x.model.r_squared));
      els.slideSummaryTableBody.innerHTML = '';
      for (const row of summaryRows) {
        const tr = document.createElement('tr');
        if (row.isHero) tr.classList.add('hero-row');
        else if (row.isComparator) tr.classList.add('comparator-row');

        const tdName = document.createElement('td');
        tdName.innerHTML = `<span class="curve-badge-dot curve-badge-dot--${row.curveIndex}"></span>${escapeHtml(row.rowLabel)}`;
        tr.appendChild(tdName);

        const tdDmax = document.createElement('td');
        tdDmax.textContent = fmtEstimate(row.model.dmax, 3, 2);
        if (row.isHero) tdDmax.dataset.kpi = 'dmax';
        tr.appendChild(tdDmax);

        const tdKd = document.createElement('td');
        tdKd.textContent = sameUnit
          ? fmtEstimate(row.model.kd, 3, 2)
          : `${fmtSig(row.model.kd.value, 3)} ${row.unit}`;
        if (row.isHero) {
          tdKd.className = 'cell-best';
          tdKd.dataset.kpi = 'kd';
        }
        tr.appendChild(tdKd);

        const tdHill = document.createElement('td');
        tdHill.textContent =
          row.model.model === 'williamson_quad' ? '1.00 (fixed)' : row.model.hill_n.value.toFixed(2);
        if (row.isHero) {
          tdHill.className = 'cell-best';
          tdHill.dataset.kpi = 'hill-n';
        }
        tr.appendChild(tdHill);

        const tdR2 = document.createElement('td');
        tdR2.textContent = row.model.r_squared.toFixed(4);
        if (Math.abs(row.model.r_squared - bestR2) < 1e-6) {
          tdR2.className = 'cell-best';
        }
        tr.appendChild(tdR2);

        els.slideSummaryTableBody.appendChild(tr);
      }
    }

    if (els.slideFootnote) {
      const c1 = curves[0].report;
      if (curves.length === 2) {
        const c2 = curves[1].report;
        const m = cmpReport.comparison;
        const ratioDesc =
          m && m.same_unit ? `; K_d(#2/#1) = ${m.kd_ratio_2_over_1.toFixed(2)}×` : '';
        const ptDesc =
          c1.protein_conc === c2.protein_conc && c1.unit === c2.unit
            ? `[P]_t = ${fmtSig(c1.protein_conc, 3)} ${c1.unit}`
            : `[P]_t = ${fmtSig(c1.protein_conc, 3)} vs ${fmtSig(c2.protein_conc, 3)} ${c1.unit}`;
        const nDesc =
          c1.n_points === c2.n_points
            ? `n = ${c1.n_points} pts/curve`
            : `n = ${c1.n_points}, ${c2.n_points} pts`;
        els.slideFootnote.textContent = `${nDesc}, ${ptDesc}${ratioDesc}; ± 1 SE.`;
      } else {
        els.slideFootnote.textContent = `Exact mass-balance Quad+Hill; n = ${c1.n_points} pts, [P]_t = ${fmtSig(c1.protein_conc, 3)} ${c1.unit}; ± 1 SE.`;
      }
    }
  }

  function renderModelTable(cmpReport) {
    els.modelTableBody.innerHTML = '';
    for (const entry of cmpReport.curves) {
      const r = entry.report;
      for (const m of [r.simple_hill, r.williamson_quad, r.quad_hill]) {
        const tr = document.createElement('tr');
        tr.dataset.curveIndex = String(entry.index);
        const isBest = m.model === r.best_model;

        const tdCurve = document.createElement('td');
        tdCurve.innerHTML = `<span class="curve-pill curve-pill-${entry.index}">#${entry.index}</span> ${escapeHtml(entry.label)}`;
        tr.appendChild(tdCurve);

        const cells = [
          isBest ? `${m.label} ★` : m.label,
          fmtEstimate(m.dmax, 4, 2),
          `${fmtEstimate(m.kd, 3, 2)} ${r.unit}`,
          fmtEstimate(m.hill_n, 3, 2),
          m.rmse.toFixed(5),
          m.r_squared.toFixed(5),
          m.aicc !== null ? m.aicc.toFixed(2) : '—',
          m.bic.toFixed(2),
          m.delta_aicc !== null ? m.delta_aicc.toFixed(2) : '—',
        ];
        cells.forEach((text) => {
          const td = document.createElement('td');
          td.textContent = text;
          tr.appendChild(td);
        });
        els.modelTableBody.appendChild(tr);
      }
    }
  }

  function renderPointsTable(cmpReport) {
    const rows = [];
    for (const entry of cmpReport.curves) {
      if (state.pointsFilter !== 'all' && String(entry.index) !== state.pointsFilter) {
        continue;
      }
      const r = entry.report;
      for (let i = 0; i < r.n_points; i += 1) {
        rows.push({
          curveIndex: entry.index,
          curveLabel: entry.label,
          unit: r.unit,
          qhPt: r.quad_hill.points[i],
          qPt: r.williamson_quad.points[i],
          hPt: r.simple_hill.points[i],
        });
      }
    }

    if (state.sortByConc) {
      rows.sort(
        (a, b) =>
          a.qhPt.ligand_total - b.qhPt.ligand_total || a.curveIndex - b.curveIndex,
      );
    }

    els.pointsTableBody.innerHTML = '';
    for (const row of rows) {
      const { curveIndex, unit, qhPt, qPt, hPt } = row;
      const tr = document.createElement('tr');
      tr.dataset.curveIndex = String(curveIndex);

      const tdIdx = document.createElement('td');
      tdIdx.className = 'mono';
      tdIdx.textContent = `${curveIndex}.${qhPt.index + 1}`;
      tr.appendChild(tdIdx);

      const tdCurve = document.createElement('td');
      tdCurve.innerHTML = `<span class="curve-pill curve-pill-${curveIndex}">#${curveIndex}</span>`;
      tr.appendChild(tdCurve);

      const cells = [
        `${fmtSig(qhPt.ligand_total, 4)} ${unit}`,
        qhPt.delta_obs.toFixed(4),
        `${fmtSig(qhPt.ligand_free, 4)} ${unit}`,
        `${qhPt.depletion_pct.toFixed(1)}%`,
        qhPt.occupancy_theta.toFixed(4),
        qhPt.delta_pred.toFixed(4),
        `${qhPt.residual >= 0 ? '+' : ''}${qhPt.residual.toFixed(4)}`,
        `${qPt.residual >= 0 ? '+' : ''}${qPt.residual.toFixed(4)}`,
        `${hPt.residual >= 0 ? '+' : ''}${hPt.residual.toFixed(4)}`,
      ];
      cells.forEach((text) => {
        const td = document.createElement('td');
        td.textContent = text;
        tr.appendChild(td);
      });
      els.pointsTableBody.appendChild(tr);
    }
  }

  function runFitFromUI() {
    const api = wasmApi;
    if (!api) return;
    saveEditorToDraft(state.activeCurveTab);

    const activeIndices = state.compareEnabled ? [1, 2] : [1];
    const parsedCurves = [];
    let anyError = false;

    for (const idx of activeIndices) {
      try {
        const indexedInput = parseDraftToIndexedInput(idx);
        // Validate single curve through WASM to catch domain errors per curve independently
        api.fit_titration_json(JSON.stringify(indexedInput.input));
        state.drafts[idx].error = null;
        parsedCurves.push(indexedInput);
      } catch (err) {
        state.drafts[idx].error = err instanceof Error ? err.message : String(err);
        anyError = true;
      }
    }

    // Show active curve's error, or if active curve is valid but other curve has an error, inform clearly
    const activeErr = state.drafts[state.activeCurveTab].error;
    if (activeErr) {
      setErrorBanner(activeErr);
    } else if (anyError) {
      const otherIdx = state.activeCurveTab === 1 ? 2 : 1;
      setErrorBanner(`Curve #${otherIdx} needs attention: ${state.drafts[otherIdx].error}`);
    } else {
      setErrorBanner(null);
    }

    if (anyError || parsedCurves.length === 0) {
      return;
    }

    try {
      const reportJson = api.fit_comparison_json(JSON.stringify({ curves: parsedCurves }));
      const cmpReport = JSON.parse(reportJson);
      const cmpCurves = JSON.parse(api.sample_comparison_curves_json(reportJson));

      state.comparisonReport = cmpReport;
      state.comparisonCurves = cmpCurves;
      renderSlideSummary(cmpReport);
      renderModelTable(cmpReport);
      renderPointsTable(cmpReport);
      redrawPlot();
      globalThis.__nmrLastReport = cmpReport;
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    }
  }

  let fitTimer = null;
  function scheduleFit() {
    state.activePairId = null;
    updatePairHighlight();
    if (fitTimer) clearTimeout(fitTimer);
    fitTimer = setTimeout(runFitFromUI, 110);
  }

  function updatePairHighlight() {
    for (const btn of els.comparisonPresetList.querySelectorAll('.preset-btn')) {
      const isActive = btn.dataset.pairId === state.activePairId;
      btn.classList.toggle('active', isActive);
      btn.setAttribute('aria-selected', String(isActive));
    }
  }

  function loadComparisonPreset(pairId) {
    const pair = state.comparisonPresets.find((p) => p.id === pairId);
    if (!pair || pair.curves.length < 2) return;
    state.activePairId = pairId;
    state.compareEnabled = true;
    els.compareModeToggle.checked = true;
    populateDraftFromPreset(1, pair.curves[0]);
    populateDraftFromPreset(2, pair.curves[1]);
    updateCurveTabUI();
    hydrateEditorFromDraft(state.activeCurveTab);
    updatePairHighlight();
    runFitFromUI();
  }

  function loadSingleMockIntoActive(presetId) {
    const preset = state.presets.find((p) => p.id === presetId);
    if (!preset) return;
    state.activePairId = null;
    updatePairHighlight();
    populateDraftFromPreset(state.activeCurveTab, preset);
    hydrateEditorFromDraft(state.activeCurveTab);
    runFitFromUI();
  }

  function setInputMode(mode) {
    const draft = state.drafts[state.activeCurveTab];
    saveEditorToDraft(state.activeCurveTab);
    draft.inputMode = mode;
    applyInputModeUI(mode);
  }

  function setPointsFilter(filter) {
    state.pointsFilter = filter;
    els.filterAllBtn.classList.toggle('active', filter === 'all');
    els.filterC1Btn.classList.toggle('active', filter === '1');
    els.filterC2Btn.classList.toggle('active', filter === '2');
    if (state.comparisonReport) {
      renderPointsTable(state.comparisonReport);
    }
  }

  // Event listeners
  els.curveTab1.addEventListener('click', () => switchCurveTab(1));
  els.curveTab2.addEventListener('click', () => switchCurveTab(2));

  els.compareModeToggle.addEventListener('change', () => {
    saveEditorToDraft(state.activeCurveTab);
    state.compareEnabled = els.compareModeToggle.checked;
    if (!state.compareEnabled && state.activeCurveTab === 2) {
      state.activeCurveTab = 1;
      hydrateEditorFromDraft(1);
    }
    updateCurveTabUI();
    runFitFromUI();
  });

  els.signalReadoutSelect?.addEventListener('change', () => {
    state.signalReadoutId = els.signalReadoutSelect.value || 'au';
    applySignalReadoutUI();
    if (state.comparisonReport) {
      renderSlideSummary(state.comparisonReport);
      redrawPlot();
    }
  });

  els.tabSeparate.addEventListener('click', () => setInputMode('separate'));
  els.tabPaste.addEventListener('click', () => setInputMode('paste'));
  els.curveLabelInput.addEventListener('input', scheduleFit);
  els.ptInput.addEventListener('input', scheduleFit);
  els.unitSelect.addEventListener('change', scheduleFit);
  els.concsInput.addEventListener('input', scheduleFit);
  els.shiftsInput.addEventListener('input', scheduleFit);
  els.pasteInput.addEventListener('input', scheduleFit);
  els.fitNowBtn.addEventListener('click', runFitFromUI);

  // Drag & drop + file browse into active curve
  const handleFile = async (file) => {
    if (!file) return;
    const text = await file.text();
    state.activePairId = null;
    updatePairHighlight();
    const draft = state.drafts[state.activeCurveTab];
    draft.inputMode = 'paste';
    draft.pasteText = text;
    applyInputModeUI('paste');
    els.pasteInput.value = text;
    runFitFromUI();
  };

  els.dropzone.addEventListener('click', () => els.fileInput.click());
  els.dropzone.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      els.fileInput.click();
    }
  });
  els.fileInput.addEventListener('change', () => {
    const file = els.fileInput.files?.[0];
    if (file) handleFile(file);
  });
  els.dropzone.addEventListener('dragover', (e) => {
    e.preventDefault();
    els.dropzone.classList.add('dragover');
  });
  els.dropzone.addEventListener('dragleave', () => {
    els.dropzone.classList.remove('dragover');
  });
  els.dropzone.addEventListener('drop', (e) => {
    e.preventDefault();
    els.dropzone.classList.remove('dragover');
    const file = e.dataTransfer?.files?.[0];
    if (file) handleFile(file);
  });

  // Plot controls
  els.scaleLinearBtn.addEventListener('click', () => {
    state.logX = false;
    els.scaleLinearBtn.classList.add('active');
    els.scaleLogBtn.classList.remove('active');
    redrawPlot();
  });
  els.scaleLogBtn.addEventListener('click', () => {
    state.logX = true;
    els.scaleLogBtn.classList.add('active');
    els.scaleLinearBtn.classList.remove('active');
    redrawPlot();
  });
  els.yRawBtn.addEventListener('click', () => {
    state.normalized = false;
    els.yRawBtn.classList.add('active');
    els.yNormBtn.classList.remove('active');
    redrawPlot();
  });
  els.yNormBtn.addEventListener('click', () => {
    state.normalized = true;
    els.yNormBtn.classList.add('active');
    els.yRawBtn.classList.remove('active');
    redrawPlot();
  });
  els.toggleHill.addEventListener('change', () => {
    state.showHill = els.toggleHill.checked;
    redrawPlot();
  });
  els.toggleQuad.addEventListener('change', () => {
    state.showQuad = els.toggleQuad.checked;
    redrawPlot();
  });
  els.toggleQuadHill.addEventListener('change', () => {
    state.showQuadHill = els.toggleQuadHill.checked;
    redrawPlot();
  });

  // Points table filter & sort controls
  els.filterAllBtn.addEventListener('click', () => setPointsFilter('all'));
  els.filterC1Btn.addEventListener('click', () => setPointsFilter('1'));
  els.filterC2Btn.addEventListener('click', () => setPointsFilter('2'));

  els.sortInputBtn.addEventListener('click', () => {
    state.sortByConc = false;
    els.sortInputBtn.classList.add('active');
    els.sortConcBtn.classList.remove('active');
    if (state.comparisonReport) renderPointsTable(state.comparisonReport);
  });
  els.sortConcBtn.addEventListener('click', () => {
    state.sortByConc = true;
    els.sortConcBtn.classList.add('active');
    els.sortInputBtn.classList.remove('active');
    if (state.comparisonReport) renderPointsTable(state.comparisonReport);
  });

  // Exports
  els.exportSvgBtn.addEventListener('click', () => {
    setExportMenuOpen(false);
    if (!state.svgEl) return;
    const svgText = serializeStandaloneSvg(state.svgEl);
    globalThis.__nmrLastExportedSvg = svgText;
    triggerDownload(svgText, 'saturation-binding-comparison.svg', 'image/svg+xml;charset=utf-8');
  });

  els.exportPngBtn.addEventListener('click', async () => {
    setExportMenuOpen(false);
    if (!state.svgEl) return;
    await exportPng300Dpi(state.svgEl, 'saturation-binding-comparison-300dpi.png');
  });

  els.exportCsvBtn.addEventListener('click', () => {
    setExportMenuOpen(false);
    if (!state.comparisonReport) return;
    const csv = buildCsvExport(state.comparisonReport, currentReadout());
    globalThis.__nmrLastExportedCsv = csv;
    triggerDownload(csv, 'saturation-binding-comparison-report.csv', 'text/csv;charset=utf-8');
  });

  els.exportJsonBtn.addEventListener('click', () => {
    setExportMenuOpen(false);
    if (!state.comparisonReport) return;
    const json = JSON.stringify(state.comparisonReport, null, 2);
    globalThis.__nmrLastExportedJson = json;
    triggerDownload(
      json,
      'saturation-binding-comparison-report.json',
      'application/json;charset=utf-8',
    );
  });

  els.copyMdBtn.addEventListener('click', async () => {
    setExportMenuOpen(false);
    if (!state.comparisonReport) return;
    const md = buildMarkdownSummary(state.comparisonReport, currentReadout());
    globalThis.__nmrLastMarkdownSummary = md;
    try {
      if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(md);
      }
    } catch {
      // Clipboard may be restricted in headless contexts
    }
    els.copyStatus.classList.remove('hidden');
    setTimeout(() => els.copyStatus.classList.add('hidden'), 1800);
  });

  // Boot WASM & preload default comparison pair
  try {
    applySignalReadoutUI();
    const api = await initWasmEngine();
    state.comparisonPresets = JSON.parse(api.list_comparison_presets_json());
    state.presets = JSON.parse(api.list_presets_json());

    els.comparisonPresetList.innerHTML = '';
    for (const pair of state.comparisonPresets) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'preset-btn';
      btn.setAttribute('role', 'tab');
      btn.setAttribute('aria-selected', 'false');
      btn.dataset.pairId = pair.id;
      btn.title = pair.subtitle;
      const title = document.createElement('span');
      title.className = 'preset-name';
      title.textContent = pair.name;
      const sub = document.createElement('span');
      sub.className = 'preset-sub';
      sub.textContent = pair.subtitle;
      btn.appendChild(title);
      btn.appendChild(sub);
      btn.addEventListener('click', () => loadComparisonPreset(pair.id));
      els.comparisonPresetList.appendChild(btn);
    }

    els.presetList.innerHTML = '';
    for (const preset of state.presets) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'mock-chip-btn preset-btn';
      btn.dataset.presetId = preset.id;
      const title = document.createElement('span');
      title.className = 'preset-name';
      title.textContent = preset.name;
      const sub = document.createElement('span');
      sub.className = 'preset-sub';
      sub.textContent = preset.subtitle;
      btn.appendChild(title);
      btn.appendChild(sub);
      btn.addEventListener('click', () => loadSingleMockIntoActive(preset.id));
      els.presetList.appendChild(btn);
    }

    loadComparisonPreset('depletion-vs-aggregation');
    globalThis.__nmrAppReady = true;
  } catch (err) {
    setErrorBanner(
      `Failed to initialize WASM solver: ${err instanceof Error ? err.message : String(err)}`,
    );
  }
}

boot();
