const SVG_NS = 'http://www.w3.org/2000/svg';

function formatSig(value, digits = 3) {
  if (!Number.isFinite(value)) return '—';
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

function formatTick(v) {
  if (v === 0) return '0';
  const abs = Math.abs(v);
  if (abs >= 10000 || abs < 0.001) {
    return v.toExponential(1);
  }
  return formatSig(v, 3);
}

function niceTicks(minV, maxV, targetCount = 5) {
  if (!Number.isFinite(minV) || !Number.isFinite(maxV) || maxV <= minV || targetCount < 2) {
    return [minV, maxV];
  }
  const span = maxV - minV;
  const rawStep = span / (targetCount - 1);
  const mag = 10 ** Math.floor(Math.log10(rawStep));
  const norm = rawStep / mag;
  const step = norm <= 1.5 ? mag : norm <= 3 ? 2 * mag : norm <= 7 ? 5 * mag : 10 * mag;

  const start = Math.ceil(minV / step) * step;
  const ticks = [];
  const eps = step * 1e-6;
  for (let val = start; val <= maxV + eps && ticks.length < 16; val += step) {
    ticks.push(Math.abs(val) < eps ? 0 : val);
  }
  return ticks.length >= 2 ? ticks : [minV, maxV];
}

function logTicks(minPos, maxPos) {
  const eMin = Math.floor(Math.log10(minPos));
  const eMax = Math.ceil(Math.log10(maxPos));
  const ticks = [];
  for (let exp = eMin; exp <= eMax; exp += 1) {
    const base = 10 ** exp;
    if (base >= minPos * 0.99 && base <= maxPos * 1.01) ticks.push(base);
    if (eMax - eMin <= 2) {
      const tri = 3 * base;
      if (tri >= minPos * 0.99 && tri <= maxPos * 1.01) ticks.push(tri);
    }
  }
  ticks.sort((a, b) => a - b);
  return ticks.length >= 2 ? ticks : [minPos, maxPos];
}

function el(tag, attrs = {}, text = null) {
  const node = document.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs)) {
    node.setAttribute(k, String(v));
  }
  if (text !== null) node.textContent = text;
  return node;
}

function diamondPoints(cx, cy, r) {
  return `${cx.toFixed(2)},${(cy - r).toFixed(2)} ${(cx + r).toFixed(2)},${cy.toFixed(2)} ${cx.toFixed(2)},${(cy + r).toFixed(2)} ${(cx - r).toFixed(2)},${cy.toFixed(2)}`;
}

function escapeHtml(str) {
  return String(str)
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;');
}

export function readThemePalette() {
  const cs = getComputedStyle(document.documentElement);
  const readVar = (name, fallback) => cs.getPropertyValue(name).trim() || fallback;
  return {
    bg: readVar('--surface', '#ffffff'),
    panelBg: readVar('--plot-panel-bg', '#fafbfd'),
    grid: readVar('--grid-color', '#e2e8f0'),
    border: readVar('--border', '#cbd5e1'),
    text: readVar('--text', '#0f172a'),
    textMuted: readVar('--text-muted', '#475569'),
    curve1: readVar('--curve1', '#0f766e'),
    curve1Secondary: readVar('--curve1-secondary', '#0d9488'),
    curve2: readVar('--curve2', '#d9480f'),
    curve2Secondary: readVar('--curve2-secondary', '#ea580c'),
    hill: readVar('--hill-color', '#d97706'),
    quad: readVar('--quad-color', '#2563eb'),
    quadHill: readVar('--quadhill-color', '#0f766e'),
    obs: readVar('--obs-color', '#0f172a'),
    obsStroke: readVar('--obs-stroke', '#ffffff'),
  };
}

const DEFAULT_SIGNAL_READOUT = {
  id: 'au',
  symbol: 'R',
  maxSymbol: 'R_max',
  unit: 'a.u.',
  obsLabel: 'R_obs',
  predLabel: 'R_pred (Q+H)',
  yAxisRaw: 'Binding Response R (a.u.)',
  yAxisNorm: 'Normalized R / R_max',
};

export function renderInteractivePlot({
  container,
  tooltipEl,
  comparisonReport,
  comparisonCurves,
  signalReadout = DEFAULT_SIGNAL_READOUT,
  logX = false,
  normalized = false,
  showHill = true,
  showQuad = true,
  showQuadHill = true,
}) {
  const signal = signalReadout || DEFAULT_SIGNAL_READOUT;
  const existingSvg = container.querySelector('svg');
  if (existingSvg) existingSvg.remove();
  if (tooltipEl) tooltipEl.classList.add('hidden');

  const palette = readThemePalette();
  const entries = comparisonReport.curves;
  const isMulti = entries.length > 1;

  const width = 900;
  const height = 588;
  const left = 76;
  const right = 26;
  const plotW = width - left - right;

  const topY0 = 24;
  const topH = 314;
  const topY1 = topY0 + topH;

  const resY0 = 376;
  const resH = 144;
  const resY1 = resY0 + resH;

  const maxXLinear = Math.max(comparisonCurves.max_conc * 1.05, comparisonCurves.min_pos_conc * 1.1);
  const logMin = Math.max(comparisonCurves.min_pos_conc * 0.45, 1e-12);
  const logMax = Math.max(comparisonCurves.max_conc * 1.2, logMin * 10);
  const breakLaneW = logX && comparisonCurves.has_zero_point ? 54 : 0;
  const xZeroPx = left + 22;
  const xPosStart = left + breakLaneW;
  const xPosW = plotW - breakLaneW;

  const mapX = (lt) => {
    if (logX) {
      if (lt <= 0) return xZeroPx;
      const frac =
        (Math.log(Math.max(lt, logMin)) - Math.log(logMin)) /
        (Math.log(logMax) - Math.log(logMin));
      return xPosStart + Math.min(1, Math.max(0, frac)) * xPosW;
    }
    return left + Math.min(1, Math.max(0, lt / maxXLinear)) * plotW;
  };

  const scaleFor = (entry) => (normalized ? Math.max(entry.report.quad_hill.dmax.value, 1e-12) : 1);

  let maxY = normalized ? 1.04 : 0.05;
  let minY = 0;
  let maxAbsRes = 1e-4;

  for (const entry of entries) {
    const ys = scaleFor(entry);
    const r = entry.report;
    maxY = Math.max(maxY, r.quad_hill.dmax.value / ys);
    if (showHill) maxY = Math.max(maxY, (r.simple_hill.dmax.value / ys) * 1.03);
    if (showQuad) maxY = Math.max(maxY, (r.williamson_quad.dmax.value / ys) * 1.03);

    for (let i = 0; i < r.n_points; i += 1) {
      const obs = r.quad_hill.points[i].delta_obs / ys;
      maxY = Math.max(maxY, obs * 1.08);
      minY = Math.min(minY, obs);
      if (showQuadHill) maxAbsRes = Math.max(maxAbsRes, Math.abs(r.quad_hill.points[i].residual / ys));
      if (showQuad) maxAbsRes = Math.max(maxAbsRes, Math.abs(r.williamson_quad.points[i].residual / ys));
      if (showHill) maxAbsRes = Math.max(maxAbsRes, Math.abs(r.simple_hill.points[i].residual / ys));
    }
  }

  const yPad = Math.max(maxY - minY, 0.05) * 0.08;
  const yMin = Math.min(0, minY - 0.25 * yPad);
  const yMax = maxY + yPad;

  const mapTopY = (v) =>
    topY1 - Math.min(1, Math.max(0, (v - yMin) / (yMax - yMin))) * topH;

  const resBound = maxAbsRes * 1.24;
  const mapResY = (r) =>
    resY1 - Math.min(1, Math.max(0, (r + resBound) / (2 * resBound))) * resH;

  const svg = el('svg', {
    xmlns: SVG_NS,
    viewBox: `0 0 ${width} ${height}`,
    width,
    height,
    role: 'img',
    'aria-label': 'Interactive Saturation-Binding Isotherm and Synchronized Residuals',
  });

  const styleNode = el('style', {});
  styleNode.textContent = `
    .nmr-bg { fill: ${palette.bg}; }
    .nmr-panel { fill: ${palette.panelBg}; stroke: ${palette.border}; stroke-width: 1; }
    .nmr-grid { stroke: ${palette.grid}; stroke-width: 1; }
    .nmr-zero { stroke: ${palette.textMuted}; stroke-opacity: 0.65; stroke-width: 1; stroke-dasharray: 4 4; }
    .nmr-tick { font: 400 11px "SFMono-Regular", Menlo, Consolas, monospace; fill: ${palette.textMuted}; }
    .nmr-label { font: 600 12px -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; fill: ${palette.text}; }
    .nmr-legend { font: 500 11px -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; fill: ${palette.text}; }
  `;
  svg.appendChild(styleNode);
  svg.appendChild(el('rect', { class: 'nmr-bg', x: 0, y: 0, width, height, rx: 4 }));
  svg.appendChild(el('rect', { class: 'nmr-panel', x: left, y: topY0, width: plotW, height: topH, rx: 4 }));
  svg.appendChild(el('rect', { class: 'nmr-panel', x: left, y: resY0, width: plotW, height: resH, rx: 4 }));

  // Y gridlines (top isotherm)
  for (const yt of niceTicks(yMin, yMax, 5)) {
    const py = mapTopY(yt);
    svg.appendChild(el('line', { class: 'nmr-grid', x1: left, y1: py.toFixed(2), x2: left + plotW, y2: py.toFixed(2) }));
    svg.appendChild(el('text', { class: 'nmr-tick', x: left - 8, y: (py + 4).toFixed(2), 'text-anchor': 'end' }, formatTick(yt)));
  }

  // Y gridlines (residuals)
  for (const yt of [-resBound * 0.75, 0, resBound * 0.75]) {
    const py = mapResY(yt);
    svg.appendChild(
      el('line', {
        class: yt === 0 ? 'nmr-zero' : 'nmr-grid',
        x1: left,
        y1: py.toFixed(2),
        x2: left + plotW,
        y2: py.toFixed(2),
      }),
    );
    svg.appendChild(el('text', { class: 'nmr-tick', x: left - 8, y: (py + 4).toFixed(2), 'text-anchor': 'end' }, formatTick(yt)));
  }

  // X gridlines & ticks
  if (logX) {
    if (comparisonCurves.has_zero_point) {
      svg.appendChild(el('line', { class: 'nmr-grid', x1: xZeroPx.toFixed(2), y1: topY0, x2: xZeroPx.toFixed(2), y2: topY1 }));
      svg.appendChild(el('line', { class: 'nmr-grid', x1: xZeroPx.toFixed(2), y1: resY0, x2: xZeroPx.toFixed(2), y2: resY1 }));
      svg.appendChild(el('text', { class: 'nmr-tick', x: xZeroPx.toFixed(2), y: resY1 + 18, 'text-anchor': 'middle' }, '0'));
      svg.appendChild(el('text', { class: 'nmr-tick', x: (xPosStart - 8).toFixed(2), y: resY1 + 18, 'text-anchor': 'middle' }, '//'));
    }
    for (const xt of logTicks(logMin, logMax)) {
      const px = mapX(xt);
      svg.appendChild(el('line', { class: 'nmr-grid', x1: px.toFixed(2), y1: topY0, x2: px.toFixed(2), y2: topY1 }));
      svg.appendChild(el('line', { class: 'nmr-grid', x1: px.toFixed(2), y1: resY0, x2: px.toFixed(2), y2: resY1 }));
      svg.appendChild(el('text', { class: 'nmr-tick', x: px.toFixed(2), y: resY1 + 18, 'text-anchor': 'middle' }, formatTick(xt)));
    }
  } else {
    for (const xt of niceTicks(0, maxXLinear, 6)) {
      const px = mapX(xt);
      svg.appendChild(el('line', { class: 'nmr-grid', x1: px.toFixed(2), y1: topY0, x2: px.toFixed(2), y2: topY1 }));
      svg.appendChild(el('line', { class: 'nmr-grid', x1: px.toFixed(2), y1: resY0, x2: px.toFixed(2), y2: resY1 }));
      svg.appendChild(el('text', { class: 'nmr-tick', x: px.toFixed(2), y: resY1 + 18, 'text-anchor': 'middle' }, formatTick(xt)));
    }
  }

  // Reference saturation asymptote line(s)
  if (normalized) {
    const satY = mapTopY(1.0);
    svg.appendChild(
      el('line', {
        x1: left,
        y1: satY.toFixed(2),
        x2: left + plotW,
        y2: satY.toFixed(2),
        stroke: palette.textMuted,
        'stroke-opacity': '0.4',
        'stroke-width': '1',
        'stroke-dasharray': '4 4',
      }),
    );
  } else if (!isMulti) {
    const dmaxY = mapTopY(entries[0].report.quad_hill.dmax.value);
    svg.appendChild(
      el('line', {
        x1: left,
        y1: dmaxY.toFixed(2),
        x2: left + plotW,
        y2: dmaxY.toFixed(2),
        stroke: palette.quadHill,
        'stroke-opacity': '0.35',
        'stroke-width': '1',
        'stroke-dasharray': '4 4',
      }),
    );
  }

  const zeroResY = mapResY(0);
  const pointMeta = [];

  for (let cIdx = 0; cIdx < entries.length; cIdx += 1) {
    const entry = entries[cIdx];
    const r = entry.report;
    const ys = scaleFor(entry);
    const sampledEntry = comparisonCurves.curves[cIdx];
    const curvePts = logX ? sampledEntry.samples.log_x : sampledEntry.samples.linear;

    const isSecond = entry.index === 2;
    const primaryColor = isSecond ? palette.curve2 : palette.curve1;
    const secondaryColor = isSecond ? palette.curve2Secondary : palette.curve1Secondary;
    const strokeQH = isMulti ? primaryColor : palette.quadHill;
    const strokeQuad = isMulti ? secondaryColor : palette.quad;
    const strokeHill = isMulti ? secondaryColor : palette.hill;

    const buildPath = (field) =>
      curvePts
        .map(
          (cp, idx) =>
            `${idx === 0 ? 'M' : 'L'}${mapX(cp.ligand_total).toFixed(2)},${mapTopY(cp[field] / ys).toFixed(2)}`,
        )
        .join(' ');

    if (showHill) {
      svg.appendChild(
        el('path', {
          'data-curve': 'simple_hill',
          'data-curve-index': String(entry.index),
          d: buildPath('simple_hill'),
          fill: 'none',
          stroke: strokeHill,
          'stroke-opacity': isMulti ? '0.68' : '0.95',
          'stroke-width': isMulti ? '1.8' : '2',
          'stroke-dasharray': '6 4',
        }),
      );
    }
    if (showQuad) {
      svg.appendChild(
        el('path', {
          'data-curve': 'williamson_quad',
          'data-curve-index': String(entry.index),
          d: buildPath('williamson_quad'),
          fill: 'none',
          stroke: strokeQuad,
          'stroke-opacity': isMulti ? '0.85' : '0.95',
          'stroke-width': isMulti ? '1.9' : '2',
          'stroke-dasharray': '2.5 3',
        }),
      );
    }
    if (showQuadHill) {
      svg.appendChild(
        el('path', {
          'data-curve': 'quad_hill',
          'data-curve-index': String(entry.index),
          d: buildPath('quad_hill'),
          fill: 'none',
          stroke: strokeQH,
          'stroke-width': '2.6',
        }),
      );
    }

    for (let i = 0; i < r.n_points; i += 1) {
      const qhPt = r.quad_hill.points[i];
      const qPt = r.williamson_quad.points[i];
      const hPt = r.simple_hill.points[i];
      const px = mapX(qhPt.ligand_total);
      const obsY = mapTopY(qhPt.delta_obs / ys);
      const resY = mapResY(qhPt.residual / ys);

      if (showHill) {
        const py = mapResY(hPt.residual / ys);
        if (isSecond) {
          svg.appendChild(
            el('polygon', {
              points: diamondPoints(px, py, 3.0),
              fill: strokeHill,
              'fill-opacity': '0.55',
            }),
          );
        } else {
          svg.appendChild(
            el('circle', {
              cx: px.toFixed(2),
              cy: py.toFixed(2),
              r: '2.6',
              fill: strokeHill,
              'fill-opacity': isMulti ? '0.55' : '0.82',
            }),
          );
        }
      }
      if (showQuad) {
        const py = mapResY(qPt.residual / ys);
        svg.appendChild(
          el('rect', {
            x: (px - 2.4).toFixed(2),
            y: (py - 2.4).toFixed(2),
            width: '4.8',
            height: '4.8',
            fill: strokeQuad,
            'fill-opacity': isMulti ? '0.62' : '0.82',
          }),
        );
      }
      if (showQuadHill) {
        svg.appendChild(
          el('line', {
            x1: px.toFixed(2),
            y1: zeroResY.toFixed(2),
            x2: px.toFixed(2),
            y2: resY.toFixed(2),
            stroke: strokeQH,
            'stroke-opacity': '0.8',
            'stroke-width': '1.4',
          }),
        );
        if (isSecond) {
          svg.appendChild(
            el('polygon', {
              points: diamondPoints(px, resY, 4.5),
              fill: strokeQH,
              stroke: palette.obsStroke,
              'stroke-width': '1',
            }),
          );
        } else {
          svg.appendChild(
            el('circle', {
              cx: px.toFixed(2),
              cy: resY.toFixed(2),
              r: '3.7',
              fill: strokeQH,
              stroke: palette.obsStroke,
              'stroke-width': '1',
            }),
          );
        }
      }

      if (isSecond) {
        svg.appendChild(
          el('polygon', {
            class: 'nmr-data-point',
            'data-curve-index': String(entry.index),
            points: diamondPoints(px, obsY, 5.6),
            fill: primaryColor,
            stroke: palette.obsStroke,
            'stroke-width': '1.5',
          }),
        );
      } else {
        svg.appendChild(
          el('circle', {
            class: 'nmr-data-point',
            'data-curve-index': String(entry.index),
            cx: px.toFixed(2),
            cy: obsY.toFixed(2),
            r: '4.6',
            fill: isMulti ? primaryColor : palette.obs,
            stroke: palette.obsStroke,
            'stroke-width': '1.5',
          }),
        );
      }

      pointMeta.push({
        curveIndex: entry.index,
        curveLabel: entry.label,
        unit: r.unit,
        color: primaryColor,
        yScale: ys,
        pointNumber: qhPt.index + 1,
        px,
        obsY,
        resY,
        qhPt,
        qPt,
        hPt,
      });
    }
  }

  // Legend box (bottom right of top panel)
  if (isMulti) {
    const legW = 342;
    const legH = 82;
    const legX = left + plotW - legW - 10;
    const legY = topY1 - legH - 10;
    const shortLabel = (s) => (s.length > 30 ? `${s.slice(0, 29)}…` : s);
    svg.appendChild(
      el('rect', {
        x: legX,
        y: legY,
        width: legW,
        height: legH,
        rx: 4,
        fill: palette.bg,
        'fill-opacity': '0.93',
        stroke: palette.border,
      }),
    );
    const e1 = entries[0];
    const e2 = entries[1];
    svg.appendChild(el('circle', { cx: legX + 16, cy: legY + 18, r: 4.3, fill: palette.curve1 }));
    svg.appendChild(
      el(
        'text',
        { class: 'nmr-legend', x: legX + 30, y: legY + 22 },
        `#1 ${shortLabel(e1.label)} (n = ${e1.report.quad_hill.hill_n.value.toFixed(2)})`,
      ),
    );
    svg.appendChild(el('polygon', { points: diamondPoints(legX + 16, legY + 38, 5.0), fill: palette.curve2 }));
    svg.appendChild(
      el(
        'text',
        { class: 'nmr-legend', x: legX + 30, y: legY + 42 },
        `#2 ${shortLabel(e2.label)} (n = ${e2.report.quad_hill.hill_n.value.toFixed(2)})`,
      ),
    );

    svg.appendChild(el('line', { x1: legX + 10, y1: legY + 62, x2: legX + 28, y2: legY + 62, stroke: palette.text, 'stroke-width': 2.4 }));
    svg.appendChild(el('text', { class: 'nmr-legend', x: legX + 33, y: legY + 66 }, 'Quad+Hill'));
    svg.appendChild(el('line', { x1: legX + 110, y1: legY + 62, x2: legX + 128, y2: legY + 62, stroke: palette.textMuted, 'stroke-width': 2, 'stroke-dasharray': '2.5 3' }));
    svg.appendChild(el('text', { class: 'nmr-legend', x: legX + 133, y: legY + 66 }, 'Quad (n=1)'));
    svg.appendChild(el('line', { x1: legX + 220, y1: legY + 62, x2: legX + 238, y2: legY + 62, stroke: palette.textMuted, 'stroke-width': 2, 'stroke-dasharray': '6 4' }));
    svg.appendChild(el('text', { class: 'nmr-legend', x: legX + 243, y: legY + 66 }, 'Hill'));
  } else {
    const r = entries[0].report;
    const legX = left + plotW - 224;
    const legY = topY1 - 92;
    svg.appendChild(
      el('rect', {
        x: legX,
        y: legY,
        width: 212,
        height: 82,
        rx: 4,
        fill: palette.bg,
        'fill-opacity': '0.92',
        stroke: palette.border,
      }),
    );
    svg.appendChild(el('circle', { cx: legX + 18, cy: legY + 18, r: 4, fill: palette.obs }));
    svg.appendChild(el('text', { class: 'nmr-legend', x: legX + 34, y: legY + 22 }, `Observed ${signal.symbol}`));
    svg.appendChild(el('line', { x1: legX + 10, y1: legY + 36, x2: legX + 26, y2: legY + 36, stroke: palette.quadHill, 'stroke-width': 2.6 }));
    svg.appendChild(el('text', { class: 'nmr-legend', x: legX + 34, y: legY + 40 }, `Quad + Hill (n = ${r.quad_hill.hill_n.value.toFixed(2)})`));
    svg.appendChild(el('line', { x1: legX + 10, y1: legY + 53, x2: legX + 26, y2: legY + 53, stroke: palette.quad, 'stroke-width': 2, 'stroke-dasharray': '3 3' }));
    svg.appendChild(el('text', { class: 'nmr-legend', x: legX + 34, y: legY + 57 }, '1:1 Quad (n = 1)'));
    svg.appendChild(el('line', { x1: legX + 10, y1: legY + 70, x2: legX + 26, y2: legY + 70, stroke: palette.hill, 'stroke-width': 2, 'stroke-dasharray': '6 4' }));
    svg.appendChild(el('text', { class: 'nmr-legend', x: legX + 34, y: legY + 74 }, `Simple Hill (n = ${r.simple_hill.hill_n.value.toFixed(2)})`));
  }

  // Axis labels
  const units = [...new Set(entries.map((e) => e.report.unit))];
  const unitLabel = units.join(' / ');
  svg.appendChild(
    el(
      'text',
      { class: 'nmr-label', x: left + plotW * 0.5, y: resY1 + 44, 'text-anchor': 'middle' },
      `Total Ligand [L]_t (${unitLabel})`,
    ),
  );
  svg.appendChild(
    el(
      'text',
      {
        class: 'nmr-label',
        transform: `translate(22 ${(topY0 + topH * 0.5).toFixed(2)}) rotate(-90)`,
        'text-anchor': 'middle',
      },
      normalized ? signal.yAxisNorm : signal.yAxisRaw,
    ),
  );
  svg.appendChild(
    el(
      'text',
      {
        class: 'nmr-label',
        transform: `translate(22 ${(resY0 + resH * 0.5).toFixed(2)}) rotate(-90)`,
        'text-anchor': 'middle',
      },
      normalized ? 'Norm. Res.' : 'Residual',
    ),
  );

  // Interactive crosshair overlay (stripped cleanly on export)
  const crosshairLine = el('line', {
    'data-interactive': 'true',
    x1: 0,
    y1: topY0,
    x2: 0,
    y2: resY1,
    stroke: palette.textMuted,
    'stroke-width': '1',
    'stroke-dasharray': '3 3',
    visibility: 'hidden',
  });
  const focusRing = el('circle', {
    'data-interactive': 'true',
    cx: 0,
    cy: 0,
    r: '8',
    fill: 'none',
    stroke: palette.curve1,
    'stroke-width': '2',
    visibility: 'hidden',
  });
  svg.appendChild(crosshairLine);
  svg.appendChild(focusRing);

  const hitArea = el('rect', {
    'data-interactive': 'true',
    x: left,
    y: topY0,
    width: plotW,
    height: resY1 - topY0,
    fill: 'transparent',
    style: 'cursor:crosshair',
  });

  const hideHover = () => {
    crosshairLine.setAttribute('visibility', 'hidden');
    focusRing.setAttribute('visibility', 'hidden');
    if (tooltipEl) tooltipEl.classList.add('hidden');
  };

  hitArea.addEventListener('pointermove', (ev) => {
    const rect = svg.getBoundingClientRect();
    if (!(rect.width > 0) || !(rect.height > 0)) return;
    const svgX = ((ev.clientX - rect.left) / rect.width) * width;
    const svgY = ((ev.clientY - rect.top) / rect.height) * height;
    const inResPanel = svgY >= resY0;

    let nearest = null;
    let bestScore = Infinity;
    for (const pm of pointMeta) {
      const dx = pm.px - svgX;
      const dy = (inResPanel ? pm.resY : pm.obsY) - svgY;
      // Weight X slightly more strongly so horizontal scrubbing tracks data smoothly, while Y disambiguates #1 vs #2
      const score = dx * dx * 1.4 + dy * dy;
      if (score < bestScore) {
        bestScore = score;
        nearest = pm;
      }
    }
    if (!nearest) return;

    crosshairLine.setAttribute('x1', nearest.px.toFixed(2));
    crosshairLine.setAttribute('x2', nearest.px.toFixed(2));
    crosshairLine.setAttribute('visibility', 'visible');
    focusRing.setAttribute('cx', nearest.px.toFixed(2));
    focusRing.setAttribute('cy', (inResPanel ? nearest.resY : nearest.obsY).toFixed(2));
    focusRing.setAttribute('stroke', nearest.color);
    focusRing.setAttribute('visibility', 'visible');

    if (tooltipEl) {
      const { qhPt, qPt, hPt, curveIndex, curveLabel, pointNumber, unit, yScale } = nearest;
      const unitSuffix = signal.unit ? ` ${escapeHtml(signal.unit)}` : '';
      const normRow = normalized
        ? `<div class="plot-tooltip-row"><span>Norm. ${escapeHtml(signal.symbol)} / ${escapeHtml(signal.maxSymbol)}:</span><span>${(qhPt.delta_obs / yScale).toFixed(4)}</span></div>`
        : '';
      tooltipEl.innerHTML = `
        <div class="plot-tooltip-title">
          <span class="curve-pill curve-pill-${curveIndex}">#${curveIndex}.${pointNumber}</span>
          <span>${escapeHtml(curveLabel)}</span>
        </div>
        <div class="plot-tooltip-row"><span>[L]_t:</span><span>${formatSig(qhPt.ligand_total, 4)} ${escapeHtml(unit)}</span></div>
        <div class="plot-tooltip-row"><span>[L]_free (Q+H):</span><span>${formatSig(qhPt.ligand_free, 4)} ${escapeHtml(unit)}</span></div>
        <div class="plot-tooltip-row"><span>Depletion:</span><span>${qhPt.depletion_pct.toFixed(1)}%</span></div>
        <div class="plot-tooltip-row"><span>${escapeHtml(signal.obsLabel)}:</span><span>${qhPt.delta_obs.toFixed(4)}${unitSuffix}</span></div>
        ${normRow}
        <div class="plot-tooltip-row"><span>${escapeHtml(signal.predLabel)}:</span><span>${qhPt.delta_pred.toFixed(4)}${unitSuffix}</span></div>
        <div class="plot-tooltip-row"><span>Res (Q+H):</span><span>${qhPt.residual >= 0 ? '+' : ''}${qhPt.residual.toFixed(4)}</span></div>
        <div class="plot-tooltip-row"><span>Res (Quad / Hill):</span><span>${qPt.residual >= 0 ? '+' : ''}${qPt.residual.toFixed(4)} / ${hPt.residual >= 0 ? '+' : ''}${hPt.residual.toFixed(4)}</span></div>
      `;
      tooltipEl.classList.remove('hidden');

      const stageRect = container.getBoundingClientRect();
      const relX = ev.clientX - stageRect.left;
      const relY = ev.clientY - stageRect.top;
      const flipLeft = relX > stageRect.width * 0.58;
      tooltipEl.style.left = flipLeft ? `${Math.max(8, relX - 245)}px` : `${relX + 14}px`;
      tooltipEl.style.top = `${Math.max(8, Math.min(stageRect.height - 175, relY - 24))}px`;
    }
  });

  hitArea.addEventListener('pointerleave', hideHover);
  svg.appendChild(hitArea);
  container.insertBefore(svg, tooltipEl || null);
  return svg;
}

export function serializeStandaloneSvg(svgEl) {
  const clone = svgEl.cloneNode(true);
  clone.querySelectorAll('[data-interactive="true"]').forEach((n) => n.remove());
  return `<?xml version="1.0" encoding="UTF-8"?>\n${new XMLSerializer().serializeToString(clone)}`;
}

export async function exportPng300Dpi(svgEl, filename = 'saturation-binding-isotherm-300dpi.png') {
  const svgMarkup = serializeStandaloneSvg(svgEl);
  const w = Number(svgEl.getAttribute('width')) || 900;
  const h = Number(svgEl.getAttribute('height')) || 588;
  const scale = 300 / 96;
  const canvas = document.createElement('canvas');
  canvas.width = Math.round(w * scale);
  canvas.height = Math.round(h * scale);
  const ctx = canvas.getContext('2d');
  const palette = readThemePalette();
  ctx.fillStyle = palette.bg;
  ctx.fillRect(0, 0, canvas.width, canvas.height);

  const blob = new Blob([svgMarkup], { type: 'image/svg+xml;charset=utf-8' });
  const url = URL.createObjectURL(blob);
  try {
    const img = await new Promise((resolve, reject) => {
      const image = new Image();
      image.onload = () => resolve(image);
      image.onerror = (err) => reject(err);
      image.src = url;
    });
    ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
    const pngBlob = await new Promise((resolve) => canvas.toBlob(resolve, 'image/png'));
    if (!pngBlob) throw new Error('Failed to encode 300-DPI PNG.');
    const pngUrl = URL.createObjectURL(pngBlob);
    const a = document.createElement('a');
    a.href = pngUrl;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(pngUrl), 1000);
    return pngBlob.size;
  } finally {
    URL.revokeObjectURL(url);
  }
}
