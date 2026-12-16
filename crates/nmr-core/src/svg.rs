use crate::fitting::{format_significant, sample_comparison_curves, sample_curves};
use crate::models::{
    ComparisonReport, CurvePoint, FitConfig, FitReport, IndexedFitReport, ValidationError,
    SCHEMA_VERSION,
};
use std::fmt::Write as _;

#[derive(Debug, Clone)]
pub struct SvgOptions {
    pub log_x: bool,
    pub normalized: bool,
    pub show_hill: bool,
    pub show_quad: bool,
    pub show_quad_hill: bool,
    pub title: Option<String>,
    pub signal_label: Option<String>,
    pub normalized_label: Option<String>,
}

impl Default for SvgOptions {
    fn default() -> Self {
        Self {
            log_x: false,
            normalized: false,
            show_hill: true,
            show_quad: true,
            show_quad_hill: true,
            title: None,
            signal_label: None,
            normalized_label: None,
        }
    }
}

fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_owned()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn nice_ticks(min_v: f64, max_v: f64, target_count: usize) -> Vec<f64> {
    if !min_v.is_finite() || !max_v.is_finite() || max_v <= min_v || target_count < 2 {
        return vec![min_v, max_v];
    }
    let span = max_v - min_v;
    let raw_step = span / (target_count - 1) as f64;
    let mag = 10.0_f64.powf(raw_step.log10().floor());
    let norm = raw_step / mag;
    let step = if norm <= 1.5 {
        mag
    } else if norm <= 3.0 {
        2.0 * mag
    } else if norm <= 7.0 {
        5.0 * mag
    } else {
        10.0 * mag
    };

    let start = (min_v / step).ceil() * step;
    let mut ticks = Vec::new();
    let mut val = start;
    let eps = step * 1e-6;
    while val <= max_v + eps && ticks.len() < 16 {
        let clean = if val.abs() < eps { 0.0 } else { val };
        ticks.push(clean);
        val += step;
    }
    if ticks.is_empty() {
        ticks.push(min_v);
        ticks.push(max_v);
    }
    ticks
}

fn nice_sym_tick(max_abs: f64) -> f64 {
    let target = max_abs.max(1e-4);
    let mag = 10.0_f64.powf(target.log10().floor());
    for m in [1.0, 1.5, 2.0, 2.5, 4.0, 5.0, 8.0, 10.0] {
        let val = m * mag;
        if val >= target * 0.88 {
            return val;
        }
    }
    10.0 * mag
}

fn log_ticks(min_pos: f64, max_pos: f64) -> Vec<f64> {
    let e_min = min_pos.log10().floor() as i32;
    let e_max = max_pos.log10().ceil() as i32;
    let mut ticks = Vec::new();
    for exp in e_min..=e_max {
        let base = 10.0_f64.powi(exp);
        if base >= min_pos * 0.99 && base <= max_pos * 1.01 {
            ticks.push(base);
        }
        if (e_max - e_min) <= 2 {
            let tri = 3.0 * base;
            if tri >= min_pos * 0.99 && tri <= max_pos * 1.01 {
                ticks.push(tri);
            }
        }
    }
    if ticks.len() < 2 {
        ticks = vec![min_pos, max_pos];
    }
    ticks.sort_by(|a, b| a.total_cmp(b));
    ticks
}

fn format_tick(v: f64) -> String {
    if v == 0.0 {
        return "0".to_owned();
    }
    let abs = v.abs();
    if abs >= 10_000.0 || abs < 0.001 {
        format!("{v:.1e}")
    } else {
        format_significant(v, 3)
    }
}

fn diamond_points(cx: f64, cy: f64, r: f64) -> String {
    format!(
        "{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} {:.2},{:.2}",
        cx,
        cy - r,
        cx + r,
        cy,
        cx,
        cy + r,
        cx - r,
        cy
    )
}

fn write_x_tick(svg: &mut String, px: f64, top_y1: f64, res_y1: f64, label: &str) {
    writeln!(
        svg,
        "<line class=\"tickmark\" x1=\"{px:.2}\" y1=\"{top_y1}\" x2=\"{px:.2}\" y2=\"{:.2}\"/>",
        top_y1 + 3.5
    )
    .ok();
    writeln!(
        svg,
        "<line class=\"tickmark\" x1=\"{px:.2}\" y1=\"{res_y1}\" x2=\"{px:.2}\" y2=\"{:.2}\"/>",
        res_y1 + 4.0
    )
    .ok();
    writeln!(
        svg,
        "<text class=\"tick\" x=\"{px:.2}\" y=\"{:.2}\" text-anchor=\"middle\">{}</text>",
        res_y1 + 17.0,
        escape_xml(label)
    )
    .ok();
}

fn write_svg_styles(svg: &mut String) {
    let serif = "\"CMU Serif\", \"Computer Modern Roman\", \"STIX Two Text\", \"DejaVu Serif\", Georgia, \"Times New Roman\", serif";
    svg.push_str("<defs><style>\n");
    writeln!(svg, "  .bg {{ fill: #ffffff; }}").ok();
    writeln!(
        svg,
        "  .title {{ font: 700 15px -apple-system, BlinkMacSystemFont, \"Inter\", \"Segoe UI\", sans-serif; fill: #111111; }}"
    )
    .ok();
    writeln!(
        svg,
        "  .subtitle {{ font: 400 11.5px {serif}; fill: #3a3a3a; }}"
    )
    .ok();
    writeln!(
        svg,
        "  .spine {{ stroke: #181818; stroke-width: 1.15; stroke-linecap: square; }}"
    )
    .ok();
    writeln!(
        svg,
        "  .tickmark {{ stroke: #181818; stroke-width: 0.95; }}"
    )
    .ok();
    writeln!(
        svg,
        "  .grid {{ stroke: #e0e0e0; stroke-width: 0.9; stroke-dasharray: 2 3; }}"
    )
    .ok();
    writeln!(
        svg,
        "  .zero {{ stroke: #3a3a3a; stroke-opacity: 0.72; stroke-width: 1; stroke-dasharray: 4 3; }}"
    )
    .ok();
    writeln!(
        svg,
        "  .tick {{ font: 400 11.5px {serif}; fill: #181818; }}"
    )
    .ok();
    writeln!(
        svg,
        "  .label {{ font: 600 12.5px {serif}; fill: #111111; }}"
    )
    .ok();
    writeln!(
        svg,
        "  .legend {{ font: 400 11.5px {serif}; fill: #111111; }}"
    )
    .ok();
    writeln!(
        svg,
        "  .legend-strong {{ font: 600 11.5px {serif}; fill: #111111; }}"
    )
    .ok();
    svg.push_str("</style></defs>\n");
}

pub fn render_svg(
    report: &FitReport,
    config: &FitConfig,
    options: &SvgOptions,
) -> Result<String, ValidationError> {
    let curves = sample_curves(report, config)?;
    let curve_pts: &[CurvePoint] = if options.log_x {
        &curves.log_x
    } else {
        &curves.linear
    };

    let y_scale = if options.normalized {
        report.quad_hill.dmax.value.max(1e-12)
    } else {
        1.0
    };

    let width = 600.0_f64;
    let height = 506.0_f64;
    let left = 68.0_f64;
    let right = 18.0_f64;
    let plot_w = width - left - right;

    let top_y0 = 72.0_f64;
    let top_h = 286.0_f64;
    let top_y1 = top_y0 + top_h;

    let res_y0 = 382.0_f64;
    let res_h = 80.0_f64;
    let res_y1 = res_y0 + res_h;

    let max_x_linear = (report.max_conc * 1.05).max(report.min_pos_conc * 1.1);
    let log_min = (report.min_pos_conc * 0.45).max(1e-12);
    let log_max = (report.max_conc * 1.2).max(log_min * 10.0);
    let break_lane_w = if options.log_x && report.has_zero_point {
        46.0
    } else {
        0.0
    };
    let x_zero_px = left + 18.0;
    let x_pos_start = left + break_lane_w;
    let x_pos_w = plot_w - break_lane_w;

    let map_x = |lt: f64| -> f64 {
        if options.log_x {
            if lt <= 0.0 {
                x_zero_px
            } else {
                let frac = ((lt.max(log_min)).ln() - log_min.ln()) / (log_max.ln() - log_min.ln());
                x_pos_start + frac.clamp(0.0, 1.0) * x_pos_w
            }
        } else {
            left + (lt / max_x_linear).clamp(0.0, 1.0) * plot_w
        }
    };

    let mut max_y = (report.quad_hill.dmax.value / y_scale).max(0.05);
    let mut min_y = 0.0_f64;
    for pt in &report.quad_hill.points {
        let obs = pt.delta_obs / y_scale;
        max_y = max_y.max(obs * 1.08);
        min_y = min_y.min(obs);
    }
    if options.show_hill {
        max_y = max_y.max((report.simple_hill.dmax.value / y_scale) * 1.04);
    }
    if options.show_quad {
        max_y = max_y.max((report.williamson_quad.dmax.value / y_scale) * 1.04);
    }
    let y_pad = (max_y - min_y).max(0.05) * 0.08;
    let y_min = (min_y - 0.25 * y_pad).min(0.0);
    let y_max = max_y + y_pad;

    let map_top_y =
        |val: f64| -> f64 { top_y1 - ((val - y_min) / (y_max - y_min)).clamp(0.0, 1.0) * top_h };

    let mut max_abs_res = 1e-4_f64;
    for i in 0..report.n_points {
        if options.show_quad_hill {
            max_abs_res = max_abs_res.max((report.quad_hill.points[i].residual / y_scale).abs());
        }
        if options.show_quad {
            max_abs_res =
                max_abs_res.max((report.williamson_quad.points[i].residual / y_scale).abs());
        }
        if options.show_hill {
            max_abs_res = max_abs_res.max((report.simple_hill.points[i].residual / y_scale).abs());
        }
    }
    let res_tick_val = nice_sym_tick(max_abs_res);
    let res_bound = (res_tick_val * 1.15).max(max_abs_res * 1.12);
    let map_res_y =
        |r: f64| -> f64 { res_y1 - ((r + res_bound) / (2.0 * res_bound)).clamp(0.0, 1.0) * res_h };

    let mut svg = String::with_capacity(16_384);
    writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" width=\"{width}\" height=\"{height}\" role=\"img\" aria-label=\"Saturation-Binding Isotherm and Residuals\">"
    )
    .ok();
    write_svg_styles(&mut svg);

    writeln!(
        svg,
        "<rect class=\"bg\" x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\"/>"
    )
    .ok();

    let title = options.title.clone().unwrap_or_else(|| {
        format!(
            "Saturation-Binding Depletion Fit ([P]_t = {} {})",
            format_significant(report.protein_conc, 4),
            report.unit
        )
    });
    let subtitle = format!(
        "K_d(Q+H) = {} {} | n_corr = {:.2} | Simple Hill n = {:.2} | {} | schema v{SCHEMA_VERSION}",
        format_significant(report.quad_hill.kd.value, 3),
        report.unit,
        report.quad_hill.hill_n.value,
        report.simple_hill.hill_n.value,
        report.diagnostic.badge,
    );
    writeln!(
        svg,
        "<text class=\"title\" x=\"{left:.2}\" y=\"22\">{}</text>",
        escape_xml(&title)
    )
    .ok();
    writeln!(
        svg,
        "<text class=\"subtitle\" x=\"{left:.2}\" y=\"40\">{}</text>",
        escape_xml(&subtitle)
    )
    .ok();

    // Horizontal dotted gridlines only + outward left Y ticks
    for yt in nice_ticks(y_min, y_max, 5) {
        let py = map_top_y(yt);
        writeln!(
            svg,
            "<line class=\"grid\" x1=\"{left}\" y1=\"{py:.2}\" x2=\"{:.2}\" y2=\"{py:.2}\"/>",
            left + plot_w
        )
        .ok();
        writeln!(
            svg,
            "<line class=\"tickmark\" x1=\"{:.2}\" y1=\"{py:.2}\" x2=\"{left}\" y2=\"{py:.2}\"/>",
            left - 4.0
        )
        .ok();
        writeln!(
            svg,
            "<text class=\"tick\" x=\"{:.2}\" y=\"{:.2}\" text-anchor=\"end\">{}</text>",
            left - 7.0,
            py + 4.0,
            format_tick(yt)
        )
        .ok();
    }

    for yt in [-res_tick_val, 0.0, res_tick_val] {
        let py = map_res_y(yt);
        let cls = if yt == 0.0 { "zero" } else { "grid" };
        writeln!(
            svg,
            "<line class=\"{cls}\" x1=\"{left}\" y1=\"{py:.2}\" x2=\"{:.2}\" y2=\"{py:.2}\"/>",
            left + plot_w
        )
        .ok();
        writeln!(
            svg,
            "<line class=\"tickmark\" x1=\"{:.2}\" y1=\"{py:.2}\" x2=\"{left}\" y2=\"{py:.2}\"/>",
            left - 4.0
        )
        .ok();
        writeln!(
            svg,
            "<text class=\"tick\" x=\"{:.2}\" y=\"{:.2}\" text-anchor=\"end\">{}</text>",
            left - 7.0,
            py + 4.0,
            format_tick(yt)
        )
        .ok();
    }

    // L-frame spines (left + bottom only)
    writeln!(
        svg,
        "<line class=\"spine\" x1=\"{left}\" y1=\"{top_y0}\" x2=\"{left}\" y2=\"{top_y1}\"/>"
    )
    .ok();
    writeln!(
        svg,
        "<line class=\"spine\" x1=\"{left}\" y1=\"{top_y1}\" x2=\"{:.2}\" y2=\"{top_y1}\"/>",
        left + plot_w
    )
    .ok();
    writeln!(
        svg,
        "<line class=\"spine\" x1=\"{left}\" y1=\"{res_y0}\" x2=\"{left}\" y2=\"{res_y1}\"/>"
    )
    .ok();
    writeln!(
        svg,
        "<line class=\"spine\" x1=\"{left}\" y1=\"{res_y1}\" x2=\"{:.2}\" y2=\"{res_y1}\"/>",
        left + plot_w
    )
    .ok();

    if options.log_x {
        if report.has_zero_point {
            write_x_tick(&mut svg, x_zero_px, top_y1, res_y1, "0");
            let bx = x_pos_start - 10.0;
            writeln!(
                svg,
                "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"10\" height=\"4\" fill=\"#ffffff\"/>",
                bx - 5.0,
                res_y1 - 2.0
            )
            .ok();
            writeln!(
                svg,
                "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"10\" height=\"4\" fill=\"#ffffff\"/>",
                bx - 5.0,
                top_y1 - 2.0
            )
            .ok();
            writeln!(
                svg,
                "<text class=\"tick\" x=\"{bx:.2}\" y=\"{:.2}\" text-anchor=\"middle\">//</text>",
                res_y1 + 17.0
            )
            .ok();
        }
        for xt in log_ticks(log_min, log_max) {
            write_x_tick(&mut svg, map_x(xt), top_y1, res_y1, &format_tick(xt));
        }
    } else {
        for xt in nice_ticks(0.0, max_x_linear, 6) {
            write_x_tick(&mut svg, map_x(xt), top_y1, res_y1, &format_tick(xt));
        }
    }

    // Asymptote line
    let dmax_ref = if options.normalized {
        1.0
    } else {
        report.quad_hill.dmax.value
    };
    let dmax_y = map_top_y(dmax_ref);
    writeln!(
        svg,
        "<line x1=\"{left}\" y1=\"{dmax_y:.2}\" x2=\"{:.2}\" y2=\"{dmax_y:.2}\" stroke=\"#58a474\" stroke-opacity=\"0.35\" stroke-width=\"0.9\" stroke-dasharray=\"4 4\"/>",
        left + plot_w
    )
    .ok();

    let build_path = |extractor: fn(&CurvePoint) -> f64| -> String {
        let mut path = String::with_capacity(curve_pts.len() * 16);
        for (idx, cp) in curve_pts.iter().enumerate() {
            let cmd = if idx == 0 { "M" } else { "L" };
            let px = map_x(cp.ligand_total);
            let py = map_top_y(extractor(cp) / y_scale);
            write!(path, "{cmd}{px:.2},{py:.2} ").ok();
        }
        path
    };

    if options.show_hill {
        let d = build_path(|cp| cp.simple_hill);
        writeln!(
            svg,
            "<path d=\"{d}\" fill=\"none\" stroke=\"#9e3b42\" stroke-opacity=\"0.88\" stroke-width=\"1.6\" stroke-dasharray=\"6 4\"/>"
        )
        .ok();
    }
    if options.show_quad {
        let d = build_path(|cp| cp.williamson_quad);
        writeln!(
            svg,
            "<path d=\"{d}\" fill=\"none\" stroke=\"#203828\" stroke-opacity=\"0.82\" stroke-width=\"1.7\" stroke-dasharray=\"2.2 3\"/>"
        )
        .ok();
    }
    if options.show_quad_hill {
        let d = build_path(|cp| cp.quad_hill);
        writeln!(
            svg,
            "<path d=\"{d}\" fill=\"none\" stroke=\"#58a474\" stroke-width=\"2.35\"/>"
        )
        .ok();
    }

    let zero_res_y = map_res_y(0.0);
    for i in 0..report.n_points {
        let lt = report.quad_hill.points[i].ligand_total;
        let px = map_x(lt);

        if options.show_hill {
            let py = map_res_y(report.simple_hill.points[i].residual / y_scale);
            writeln!(
                svg,
                "<circle cx=\"{px:.2}\" cy=\"{py:.2}\" r=\"2.5\" fill=\"#9e3b42\" fill-opacity=\"0.72\"/>"
            )
            .ok();
        }
        if options.show_quad {
            let py = map_res_y(report.williamson_quad.points[i].residual / y_scale);
            writeln!(
                svg,
                "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"4.6\" height=\"4.6\" fill=\"#203828\" fill-opacity=\"0.70\"/>",
                px - 2.3,
                py - 2.3
            )
            .ok();
        }
        if options.show_quad_hill {
            let py = map_res_y(report.quad_hill.points[i].residual / y_scale);
            writeln!(
                svg,
                "<line x1=\"{px:.2}\" y1=\"{zero_res_y:.2}\" x2=\"{px:.2}\" y2=\"{py:.2}\" stroke=\"#58a474\" stroke-opacity=\"0.8\" stroke-width=\"1.25\"/>"
            )
            .ok();
            writeln!(
                svg,
                "<circle cx=\"{px:.2}\" cy=\"{py:.2}\" r=\"3.6\" fill=\"#88fcb0\" stroke=\"#181818\" stroke-width=\"1.0\"/>"
            )
            .ok();
        }

        let obs_y = map_top_y(report.quad_hill.points[i].delta_obs / y_scale);
        writeln!(
            svg,
            "<circle cx=\"{px:.2}\" cy=\"{obs_y:.2}\" r=\"4.6\" fill=\"#88fcb0\" stroke=\"#181818\" stroke-width=\"1.15\"/>"
        )
        .ok();
    }

    // Frameless top legend above top_y0
    let lx = left + 4.0;
    let ly = 58.0;
    writeln!(
        svg,
        "<circle cx=\"{lx:.2}\" cy=\"{:.2}\" r=\"4.0\" fill=\"#88fcb0\" stroke=\"#181818\" stroke-width=\"1.0\"/><text class=\"legend-strong\" x=\"{:.2}\" y=\"{ly:.2}\">Observed</text>",
        ly - 4.0,
        lx + 9.0
    )
    .ok();
    writeln!(
        svg,
        "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"#58a474\" stroke-width=\"2.3\"/><text class=\"legend\" x=\"{:.2}\" y=\"{ly:.2}\">Quad+Hill (n_corr = {:.2})</text>",
        lx + 72.0,
        ly - 4.0,
        lx + 90.0,
        ly - 4.0,
        lx + 96.0,
        report.quad_hill.hill_n.value
    )
    .ok();
    writeln!(
        svg,
        "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"#203828\" stroke-width=\"1.7\" stroke-dasharray=\"2.2 3\"/><text class=\"legend\" x=\"{:.2}\" y=\"{ly:.2}\">1:1 Quad (n = 1)</text>",
        lx + 244.0,
        ly - 4.0,
        lx + 262.0,
        ly - 4.0,
        lx + 268.0
    )
    .ok();
    writeln!(
        svg,
        "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"#9e3b42\" stroke-width=\"1.6\" stroke-dasharray=\"6 4\"/><text class=\"legend\" x=\"{:.2}\" y=\"{ly:.2}\">Simple Hill (n = {:.2})</text>",
        lx + 368.0,
        ly - 4.0,
        lx + 386.0,
        ly - 4.0,
        lx + 392.0,
        report.simple_hill.hill_n.value
    )
    .ok();

    let y_axis_label = if options.normalized {
        options
            .normalized_label
            .as_deref()
            .unwrap_or("Normalized Response R / R_max")
    } else {
        options
            .signal_label
            .as_deref()
            .unwrap_or("Binding Response R (a.u.)")
    };
    let res_axis_label = if options.normalized {
        "Norm. Res."
    } else {
        "Residual"
    };

    writeln!(
        svg,
        "<text class=\"label\" x=\"{:.2}\" y=\"{:.2}\" text-anchor=\"middle\">Total Ligand [L]_t ({})</text>",
        left + plot_w * 0.5,
        res_y1 + 38.0,
        escape_xml(&report.unit)
    )
    .ok();
    writeln!(
        svg,
        "<text class=\"label\" transform=\"translate(17 {:.2}) rotate(-90)\" text-anchor=\"middle\">{}</text>",
        top_y0 + top_h * 0.5,
        escape_xml(y_axis_label)
    )
    .ok();
    writeln!(
        svg,
        "<text class=\"label\" transform=\"translate(17 {:.2}) rotate(-90)\" text-anchor=\"middle\">{res_axis_label}</text>",
        res_y0 + res_h * 0.5
    )
    .ok();

    svg.push_str("</svg>\n");
    Ok(svg)
}

/// Publication-grade single or dual-curve SVG renderer with synchronized residuals
/// and optional `R / R_max` normalization in TerraBind-Mint style.
pub fn render_comparison_svg(
    comparison: &ComparisonReport,
    config: &FitConfig,
    options: &SvgOptions,
) -> Result<String, ValidationError> {
    if comparison.curves.is_empty() {
        return Err(ValidationError::new(
            "ComparisonReport must contain at least one curve.",
        ));
    }
    if comparison.curves.len() == 1 {
        let single = &comparison.curves[0];
        let mut opts = options.clone();
        if opts.title.is_none() {
            opts.title = Some(format!(
                "#{} {} ([P]_t = {} {})",
                single.index,
                single.label,
                format_significant(single.report.protein_conc, 4),
                single.report.unit
            ));
        }
        return render_svg(&single.report, config, &opts);
    }

    let sampled = sample_comparison_curves(comparison, config)?;

    let width = 620.0_f64;
    let height = 524.0_f64;
    let left = 68.0_f64;
    let right = 18.0_f64;
    let plot_w = width - left - right;

    let top_y0 = 88.0_f64;
    let top_h = 286.0_f64;
    let top_y1 = top_y0 + top_h;

    let res_y0 = 398.0_f64;
    let res_h = 80.0_f64;
    let res_y1 = res_y0 + res_h;

    let max_x_linear = (sampled.max_conc * 1.05).max(sampled.min_pos_conc * 1.1);
    let log_min = (sampled.min_pos_conc * 0.45).max(1e-12);
    let log_max = (sampled.max_conc * 1.2).max(log_min * 10.0);
    let break_lane_w = if options.log_x && sampled.has_zero_point {
        46.0
    } else {
        0.0
    };
    let x_zero_px = left + 18.0;
    let x_pos_start = left + break_lane_w;
    let x_pos_w = plot_w - break_lane_w;

    let map_x = |lt: f64| -> f64 {
        if options.log_x {
            if lt <= 0.0 {
                x_zero_px
            } else {
                let frac = ((lt.max(log_min)).ln() - log_min.ln()) / (log_max.ln() - log_min.ln());
                x_pos_start + frac.clamp(0.0, 1.0) * x_pos_w
            }
        } else {
            left + (lt / max_x_linear).clamp(0.0, 1.0) * plot_w
        }
    };

    let scale_for = |entry: &IndexedFitReport| -> f64 {
        if options.normalized {
            entry.report.quad_hill.dmax.value.max(1e-12)
        } else {
            1.0
        }
    };

    let mut max_y: f64 = if options.normalized { 1.04 } else { 0.05 };
    let mut min_y = 0.0_f64;
    let mut max_abs_res = 1e-4_f64;

    for entry in &comparison.curves {
        let ys = scale_for(entry);
        let r = &entry.report;
        max_y = max_y.max(r.quad_hill.dmax.value / ys);
        if options.show_hill {
            max_y = max_y.max((r.simple_hill.dmax.value / ys) * 1.03);
        }
        if options.show_quad {
            max_y = max_y.max((r.williamson_quad.dmax.value / ys) * 1.03);
        }
        for i in 0..r.n_points {
            let obs = r.quad_hill.points[i].delta_obs / ys;
            max_y = max_y.max(obs * 1.08);
            min_y = min_y.min(obs);
            if options.show_quad_hill {
                max_abs_res = max_abs_res.max((r.quad_hill.points[i].residual / ys).abs());
            }
            if options.show_quad {
                max_abs_res = max_abs_res.max((r.williamson_quad.points[i].residual / ys).abs());
            }
            if options.show_hill {
                max_abs_res = max_abs_res.max((r.simple_hill.points[i].residual / ys).abs());
            }
        }
    }

    let y_pad = (max_y - min_y).max(0.05) * 0.08;
    let y_min = (min_y - 0.25 * y_pad).min(0.0);
    let y_max = max_y + y_pad;
    let map_top_y =
        |val: f64| -> f64 { top_y1 - ((val - y_min) / (y_max - y_min)).clamp(0.0, 1.0) * top_h };

    let res_tick_val = nice_sym_tick(max_abs_res);
    let res_bound = (res_tick_val * 1.15).max(max_abs_res * 1.12);
    let map_res_y =
        |r: f64| -> f64 { res_y1 - ((r + res_bound) / (2.0 * res_bound)).clamp(0.0, 1.0) * res_h };

    let c1 = &comparison.curves[0];
    let c2 = &comparison.curves[1];

    let title_text = options.title.clone().unwrap_or_else(|| {
        format!(
            "Comparison: #1 {} vs #2 {}",
            truncate_chars(&c1.label, 24),
            truncate_chars(&c2.label, 24)
        )
    });

    let subtitle_text = if let Some(metrics) = &comparison.comparison {
        let ratio_str = if metrics.same_unit {
            format!("K_d(#2/#1) = {:.2}x", metrics.kd_ratio_2_over_1)
        } else {
            format!("Units differ ({} vs {})", metrics.unit_1, metrics.unit_2)
        };
        format!(
            "#1 K_d = {} {} (n_corr={:.2}) | #2 K_d = {} {} (n_corr={:.2}) | {}",
            format_significant(c1.report.quad_hill.kd.value, 3),
            c1.report.unit,
            c1.report.quad_hill.hill_n.value,
            format_significant(c2.report.quad_hill.kd.value, 3),
            c2.report.unit,
            c2.report.quad_hill.hill_n.value,
            ratio_str
        )
    } else {
        format!(
            "#1 {} | #2 {}",
            c1.report.diagnostic.badge, c2.report.diagnostic.badge
        )
    };

    let mut svg = String::with_capacity(24_576);
    writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" width=\"{width}\" height=\"{height}\" role=\"img\" aria-label=\"Saturation-Binding Multi-Curve Comparison\">"
    )
    .ok();
    write_svg_styles(&mut svg);

    writeln!(
        svg,
        "<rect class=\"bg\" x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\"/>"
    )
    .ok();
    writeln!(
        svg,
        "<text class=\"title\" x=\"{left:.2}\" y=\"22\">{}</text>",
        escape_xml(&title_text)
    )
    .ok();
    writeln!(
        svg,
        "<text class=\"subtitle\" x=\"{left:.2}\" y=\"40\">{}</text>",
        escape_xml(&subtitle_text)
    )
    .ok();

    // Horizontal dotted gridlines + outward left Y ticks
    for yt in nice_ticks(y_min, y_max, 5) {
        let py = map_top_y(yt);
        writeln!(
            svg,
            "<line class=\"grid\" x1=\"{left}\" y1=\"{py:.2}\" x2=\"{:.2}\" y2=\"{py:.2}\"/>",
            left + plot_w
        )
        .ok();
        writeln!(
            svg,
            "<line class=\"tickmark\" x1=\"{:.2}\" y1=\"{py:.2}\" x2=\"{left}\" y2=\"{py:.2}\"/>",
            left - 4.0
        )
        .ok();
        writeln!(
            svg,
            "<text class=\"tick\" x=\"{:.2}\" y=\"{:.2}\" text-anchor=\"end\">{}</text>",
            left - 7.0,
            py + 4.0,
            format_tick(yt)
        )
        .ok();
    }

    for yt in [-res_tick_val, 0.0, res_tick_val] {
        let py = map_res_y(yt);
        let cls = if yt == 0.0 { "zero" } else { "grid" };
        writeln!(
            svg,
            "<line class=\"{cls}\" x1=\"{left}\" y1=\"{py:.2}\" x2=\"{:.2}\" y2=\"{py:.2}\"/>",
            left + plot_w
        )
        .ok();
        writeln!(
            svg,
            "<line class=\"tickmark\" x1=\"{:.2}\" y1=\"{py:.2}\" x2=\"{left}\" y2=\"{py:.2}\"/>",
            left - 4.0
        )
        .ok();
        writeln!(
            svg,
            "<text class=\"tick\" x=\"{:.2}\" y=\"{:.2}\" text-anchor=\"end\">{}</text>",
            left - 7.0,
            py + 4.0,
            format_tick(yt)
        )
        .ok();
    }

    // L-frame spines (left + bottom only)
    writeln!(
        svg,
        "<line class=\"spine\" x1=\"{left}\" y1=\"{top_y0}\" x2=\"{left}\" y2=\"{top_y1}\"/>"
    )
    .ok();
    writeln!(
        svg,
        "<line class=\"spine\" x1=\"{left}\" y1=\"{top_y1}\" x2=\"{:.2}\" y2=\"{top_y1}\"/>",
        left + plot_w
    )
    .ok();
    writeln!(
        svg,
        "<line class=\"spine\" x1=\"{left}\" y1=\"{res_y0}\" x2=\"{left}\" y2=\"{res_y1}\"/>"
    )
    .ok();
    writeln!(
        svg,
        "<line class=\"spine\" x1=\"{left}\" y1=\"{res_y1}\" x2=\"{:.2}\" y2=\"{res_y1}\"/>",
        left + plot_w
    )
    .ok();

    if options.log_x {
        if sampled.has_zero_point {
            write_x_tick(&mut svg, x_zero_px, top_y1, res_y1, "0");
            let bx = x_pos_start - 10.0;
            writeln!(
                svg,
                "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"10\" height=\"4\" fill=\"#ffffff\"/>",
                bx - 5.0,
                res_y1 - 2.0
            )
            .ok();
            writeln!(
                svg,
                "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"10\" height=\"4\" fill=\"#ffffff\"/>",
                bx - 5.0,
                top_y1 - 2.0
            )
            .ok();
            writeln!(
                svg,
                "<text class=\"tick\" x=\"{bx:.2}\" y=\"{:.2}\" text-anchor=\"middle\">//</text>",
                res_y1 + 17.0
            )
            .ok();
        }
        for xt in log_ticks(log_min, log_max) {
            write_x_tick(&mut svg, map_x(xt), top_y1, res_y1, &format_tick(xt));
        }
    } else {
        for xt in nice_ticks(0.0, max_x_linear, 6) {
            write_x_tick(&mut svg, map_x(xt), top_y1, res_y1, &format_tick(xt));
        }
    }

    if options.normalized {
        let sat_y = map_top_y(1.0);
        writeln!(
            svg,
            "<line x1=\"{left}\" y1=\"{sat_y:.2}\" x2=\"{:.2}\" y2=\"{sat_y:.2}\" stroke=\"#3a3a3a\" stroke-opacity=\"0.42\" stroke-width=\"0.9\" stroke-dasharray=\"4 4\"/>",
            left + plot_w
        )
        .ok();
    }

    let zero_res_y = map_res_y(0.0);

    for (idx_pos, entry) in comparison.curves.iter().enumerate() {
        let r = &entry.report;
        let ys = scale_for(entry);
        let curve_pts = if options.log_x {
            &sampled.curves[idx_pos].samples.log_x
        } else {
            &sampled.curves[idx_pos].samples.linear
        };

        let is_second = entry.index == 2;
        let fill_color = if is_second { "#e5989b" } else { "#88fcb0" };
        let stroke_qh = if is_second { "#9e3b42" } else { "#58a474" };
        let stroke_quad = if is_second { "#6b1e24" } else { "#203828" };
        let stroke_hill = if is_second { "#9e3b42" } else { "#4a4a4a" };

        let build_path = |extractor: fn(&CurvePoint) -> f64| -> String {
            let mut path = String::with_capacity(curve_pts.len() * 16);
            for (idx, cp) in curve_pts.iter().enumerate() {
                let cmd = if idx == 0 { "M" } else { "L" };
                let px = map_x(cp.ligand_total);
                let py = map_top_y(extractor(cp) / ys);
                write!(path, "{cmd}{px:.2},{py:.2} ").ok();
            }
            path
        };

        if options.show_hill {
            let d = build_path(|cp| cp.simple_hill);
            writeln!(
                svg,
                "<path d=\"{d}\" fill=\"none\" stroke=\"{stroke_hill}\" stroke-opacity=\"0.72\" stroke-width=\"1.6\" stroke-dasharray=\"6 4\"/>"
            )
            .ok();
        }
        if options.show_quad {
            let d = build_path(|cp| cp.williamson_quad);
            writeln!(
                svg,
                "<path d=\"{d}\" fill=\"none\" stroke=\"{stroke_quad}\" stroke-opacity=\"0.82\" stroke-width=\"1.7\" stroke-dasharray=\"2.2 3\"/>"
            )
            .ok();
        }
        if options.show_quad_hill {
            let d = build_path(|cp| cp.quad_hill);
            writeln!(
                svg,
                "<path d=\"{d}\" fill=\"none\" stroke=\"{stroke_qh}\" stroke-width=\"2.35\"/>"
            )
            .ok();
        }

        for i in 0..r.n_points {
            let qh_pt = &r.quad_hill.points[i];
            let q_pt = &r.williamson_quad.points[i];
            let h_pt = &r.simple_hill.points[i];
            let px = map_x(qh_pt.ligand_total);
            let obs_y = map_top_y(qh_pt.delta_obs / ys);
            let res_y = map_res_y(qh_pt.residual / ys);

            if options.show_hill {
                let py = map_res_y(h_pt.residual / ys);
                if is_second {
                    writeln!(
                        svg,
                        "<polygon points=\"{}\" fill=\"{stroke_hill}\" fill-opacity=\"0.62\"/>",
                        diamond_points(px, py, 2.8)
                    )
                    .ok();
                } else {
                    writeln!(
                        svg,
                        "<circle cx=\"{px:.2}\" cy=\"{py:.2}\" r=\"2.5\" fill=\"{stroke_hill}\" fill-opacity=\"0.68\"/>"
                    )
                    .ok();
                }
            }
            if options.show_quad {
                let py = map_res_y(q_pt.residual / ys);
                writeln!(
                    svg,
                    "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"4.6\" height=\"4.6\" fill=\"{stroke_quad}\" fill-opacity=\"0.68\"/>",
                    px - 2.3,
                    py - 2.3
                )
                .ok();
            }
            if options.show_quad_hill {
                writeln!(
                    svg,
                    "<line x1=\"{px:.2}\" y1=\"{zero_res_y:.2}\" x2=\"{px:.2}\" y2=\"{res_y:.2}\" stroke=\"{stroke_qh}\" stroke-opacity=\"0.78\" stroke-width=\"1.25\"/>"
                )
                .ok();
                if is_second {
                    writeln!(
                        svg,
                        "<polygon points=\"{}\" fill=\"{fill_color}\" stroke=\"#181818\" stroke-width=\"1.0\"/>",
                        diamond_points(px, res_y, 4.4)
                    )
                    .ok();
                } else {
                    writeln!(
                        svg,
                        "<circle cx=\"{px:.2}\" cy=\"{res_y:.2}\" r=\"3.6\" fill=\"{fill_color}\" stroke=\"#181818\" stroke-width=\"1.0\"/>"
                    )
                    .ok();
                }
            }

            if is_second {
                writeln!(
                    svg,
                    "<polygon points=\"{}\" fill=\"{fill_color}\" stroke=\"#181818\" stroke-width=\"1.15\"/>",
                    diamond_points(px, obs_y, 5.4)
                )
                .ok();
            } else {
                writeln!(
                    svg,
                    "<circle cx=\"{px:.2}\" cy=\"{obs_y:.2}\" r=\"4.6\" fill=\"{fill_color}\" stroke=\"#181818\" stroke-width=\"1.15\"/>"
                )
                .ok();
            }
        }
    }

    // Frameless 2-row legend above top_y0 (no rectangle border)
    let x1 = left + 6.0;
    let x2 = left + (plot_w * 0.46).round();
    writeln!(
        svg,
        "<circle cx=\"{x1:.2}\" cy=\"58\" r=\"4.0\" fill=\"#88fcb0\" stroke=\"#181818\" stroke-width=\"1.0\"/><text class=\"legend-strong\" x=\"{:.2}\" y=\"62\">#1 {} (n={:.2})</text>",
        x1 + 9.0,
        escape_xml(&truncate_chars(&c1.label, 21)),
        c1.report.quad_hill.hill_n.value
    )
    .ok();
    writeln!(
        svg,
        "<polygon points=\"{}\" fill=\"#e5989b\" stroke=\"#181818\" stroke-width=\"1.0\"/><text class=\"legend-strong\" x=\"{:.2}\" y=\"62\">#2 {} (n={:.2})</text>",
        diamond_points(x2, 58.0, 4.6),
        x2 + 9.0,
        escape_xml(&truncate_chars(&c2.label, 21)),
        c2.report.quad_hill.hill_n.value
    )
    .ok();

    let mx = left + 2.0;
    writeln!(
        svg,
        "<line x1=\"{mx:.2}\" y1=\"76\" x2=\"{:.2}\" y2=\"76\" stroke=\"#58a474\" stroke-width=\"2.3\"/><text class=\"legend\" x=\"{:.2}\" y=\"80\">Quad+Hill (exact)</text>\
         <line x1=\"{:.2}\" y1=\"76\" x2=\"{:.2}\" y2=\"76\" stroke=\"#203828\" stroke-width=\"1.7\" stroke-dasharray=\"2.2 3\"/><text class=\"legend\" x=\"{:.2}\" y=\"80\">1:1 Quad (n = 1)</text>\
         <line x1=\"{:.2}\" y1=\"76\" x2=\"{:.2}\" y2=\"76\" stroke=\"#4a4a4a\" stroke-width=\"1.6\" stroke-dasharray=\"6 4\"/><text class=\"legend\" x=\"{:.2}\" y=\"80\">Simple Hill</text>",
        mx + 18.0,
        mx + 24.0,
        mx + 142.0,
        mx + 160.0,
        mx + 166.0,
        mx + 278.0,
        mx + 296.0,
        mx + 302.0
    )
    .ok();

    let x_unit = if c1.report.unit == c2.report.unit {
        c1.report.unit.clone()
    } else {
        format!("{} / {}", c1.report.unit, c2.report.unit)
    };
    let y_axis_label = if options.normalized {
        options
            .normalized_label
            .as_deref()
            .unwrap_or("Normalized Response R / R_max")
    } else {
        options
            .signal_label
            .as_deref()
            .unwrap_or("Binding Response R (a.u.)")
    };
    let res_axis_label = if options.normalized {
        "Norm. Res."
    } else {
        "Residual"
    };

    writeln!(
        svg,
        "<text class=\"label\" x=\"{:.2}\" y=\"{:.2}\" text-anchor=\"middle\">Total Ligand [L]_t ({})</text>",
        left + plot_w * 0.5,
        res_y1 + 38.0,
        escape_xml(&x_unit)
    )
    .ok();
    writeln!(
        svg,
        "<text class=\"label\" transform=\"translate(17 {:.2}) rotate(-90)\" text-anchor=\"middle\">{}</text>",
        top_y0 + top_h * 0.5,
        escape_xml(y_axis_label)
    )
    .ok();
    writeln!(
        svg,
        "<text class=\"label\" transform=\"translate(17 {:.2}) rotate(-90)\" text-anchor=\"middle\">{res_axis_label}</text>",
        res_y0 + res_h * 0.5
    )
    .ok();

    svg.push_str("</svg>\n");
    Ok(svg)
}
