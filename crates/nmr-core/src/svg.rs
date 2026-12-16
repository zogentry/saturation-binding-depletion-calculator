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

    let width = 860.0_f64;
    let height = 580.0_f64;
    let left = 78.0_f64;
    let right = 34.0_f64;
    let plot_w = width - left - right;

    let top_y0 = 64.0_f64;
    let top_h = 286.0_f64;
    let top_y1 = top_y0 + top_h;

    let res_y0 = 382.0_f64;
    let res_h = 132.0_f64;
    let res_y1 = res_y0 + res_h;

    let max_x_linear = (report.max_conc * 1.05).max(report.min_pos_conc * 1.1);
    let log_min = (report.min_pos_conc * 0.45).max(1e-12);
    let log_max = (report.max_conc * 1.2).max(log_min * 10.0);
    let break_lane_w = if options.log_x && report.has_zero_point {
        54.0
    } else {
        0.0
    };
    let x_zero_px = left + 22.0;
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
    let res_bound = max_abs_res * 1.22;
    let map_res_y =
        |r: f64| -> f64 { res_y1 - ((r + res_bound) / (2.0 * res_bound)).clamp(0.0, 1.0) * res_h };

    let mut svg = String::with_capacity(16_384);
    writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" width=\"{width}\" height=\"{height}\" role=\"img\" aria-label=\"Saturation-Binding Isotherm and Residuals\">"
    )
    .ok();
    writeln!(
        svg,
        "<style>\
         .bg{{fill:#ffffff;}}\
         .panel{{fill:#f8fafc;stroke:#cbd5e1;stroke-width:1;}}\
         .grid{{stroke:#e2e8f0;stroke-width:1;}}\
         .axis{{stroke:#64748b;stroke-width:1.2;}}\
         .zero-line{{stroke:#94a3b8;stroke-width:1;stroke-dasharray:4 4;}}\
         .title{{font:600 15px -apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;fill:#0f172a;}}\
         .subtitle{{font:400 11.5px 'SFMono-Regular',Menlo,Consolas,monospace;fill:#475569;}}\
         .tick{{font:400 11px 'SFMono-Regular',Menlo,Consolas,monospace;fill:#475569;}}\
         .label{{font:600 12px -apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;fill:#1e293b;}}\
         .legend{{font:500 11px -apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;fill:#1e293b;}}\
         </style>"
    )
    .ok();

    writeln!(
        svg,
        "<rect class=\"bg\" x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\"/>"
    )
    .ok();

    let title_text = options.title.clone().unwrap_or_else(|| {
        format!(
            "Saturation-Binding Isotherm ([P]_t = {} {})",
            format_significant(report.protein_conc, 4),
            report.unit
        )
    });
    let subtitle_text = format!(
        "Quad+Hill: Kd = {} {} | n = {:.2} | R_max = {:.3} | R2 = {:.4} | {}",
        format_significant(report.quad_hill.kd.value, 3),
        report.unit,
        report.quad_hill.hill_n.value,
        report.quad_hill.dmax.value,
        report.quad_hill.r_squared,
        report.diagnostic.badge
    );

    writeln!(
        svg,
        "<text class=\"title\" x=\"{left}\" y=\"26\">{}</text>",
        escape_xml(&title_text)
    )
    .ok();
    writeln!(
        svg,
        "<text class=\"subtitle\" x=\"{left}\" y=\"44\">{}</text>",
        escape_xml(&subtitle_text)
    )
    .ok();

    writeln!(
        svg,
        "<rect class=\"panel\" x=\"{left}\" y=\"{top_y0}\" width=\"{plot_w}\" height=\"{top_h}\" rx=\"4\"/>"
    )
    .ok();
    writeln!(
        svg,
        "<rect class=\"panel\" x=\"{left}\" y=\"{res_y0}\" width=\"{plot_w}\" height=\"{res_h}\" rx=\"4\"/>"
    )
    .ok();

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
            "<text class=\"tick\" x=\"{:.2}\" y=\"{:.2}\" text-anchor=\"end\">{}</text>",
            left - 8.0,
            py + 4.0,
            escape_xml(&format_tick(yt))
        )
        .ok();
    }

    for yt in [-res_bound * 0.75, 0.0, res_bound * 0.75] {
        let py = map_res_y(yt);
        let cls = if yt == 0.0 { "zero-line" } else { "grid" };
        writeln!(
            svg,
            "<line class=\"{cls}\" x1=\"{left}\" y1=\"{py:.2}\" x2=\"{:.2}\" y2=\"{py:.2}\"/>",
            left + plot_w
        )
        .ok();
        writeln!(
            svg,
            "<text class=\"tick\" x=\"{:.2}\" y=\"{:.2}\" text-anchor=\"end\">{}</text>",
            left - 8.0,
            py + 4.0,
            escape_xml(&format_tick(yt))
        )
        .ok();
    }

    if options.log_x {
        if report.has_zero_point {
            writeln!(
                svg,
                "<line class=\"grid\" x1=\"{x_zero_px:.2}\" y1=\"{top_y0}\" x2=\"{x_zero_px:.2}\" y2=\"{top_y1}\"/>"
            )
            .ok();
            writeln!(
                svg,
                "<line class=\"grid\" x1=\"{x_zero_px:.2}\" y1=\"{res_y0}\" x2=\"{x_zero_px:.2}\" y2=\"{res_y1}\"/>"
            )
            .ok();
            writeln!(
                svg,
                "<text class=\"tick\" x=\"{x_zero_px:.2}\" y=\"{:.2}\" text-anchor=\"middle\">0</text>",
                res_y1 + 18.0
            )
            .ok();
            let brk = x_pos_start - 8.0;
            writeln!(
                svg,
                "<text class=\"tick\" x=\"{brk:.2}\" y=\"{:.2}\" text-anchor=\"middle\">//</text>",
                res_y1 + 18.0
            )
            .ok();
        }
        for xt in log_ticks(log_min, log_max) {
            let px = map_x(xt);
            writeln!(
                svg,
                "<line class=\"grid\" x1=\"{px:.2}\" y1=\"{top_y0}\" x2=\"{px:.2}\" y2=\"{top_y1}\"/>"
            )
            .ok();
            writeln!(
                svg,
                "<line class=\"grid\" x1=\"{px:.2}\" y1=\"{res_y0}\" x2=\"{px:.2}\" y2=\"{res_y1}\"/>"
            )
            .ok();
            writeln!(
                svg,
                "<text class=\"tick\" x=\"{px:.2}\" y=\"{:.2}\" text-anchor=\"middle\">{}</text>",
                res_y1 + 18.0,
                escape_xml(&format_tick(xt))
            )
            .ok();
        }
    } else {
        for xt in nice_ticks(0.0, max_x_linear, 6) {
            let px = map_x(xt);
            writeln!(
                svg,
                "<line class=\"grid\" x1=\"{px:.2}\" y1=\"{top_y0}\" x2=\"{px:.2}\" y2=\"{top_y1}\"/>"
            )
            .ok();
            writeln!(
                svg,
                "<line class=\"grid\" x1=\"{px:.2}\" y1=\"{res_y0}\" x2=\"{px:.2}\" y2=\"{res_y1}\"/>"
            )
            .ok();
            writeln!(
                svg,
                "<text class=\"tick\" x=\"{px:.2}\" y=\"{:.2}\" text-anchor=\"middle\">{}</text>",
                res_y1 + 18.0,
                escape_xml(&format_tick(xt))
            )
            .ok();
        }
    }

    let dmax_y = map_top_y(report.quad_hill.dmax.value / y_scale);
    writeln!(
        svg,
        "<line stroke=\"#0f766e\" stroke-opacity=\"0.35\" stroke-width=\"1\" stroke-dasharray=\"3 4\" x1=\"{left}\" y1=\"{dmax_y:.2}\" x2=\"{:.2}\" y2=\"{dmax_y:.2}\"/>",
        left + plot_w
    )
    .ok();

    let build_path = |extract: fn(&CurvePoint) -> f64| -> String {
        let mut d = String::new();
        for (i, cp) in curve_pts.iter().enumerate() {
            let px = map_x(cp.ligand_total);
            let py = map_top_y(extract(cp) / y_scale);
            if i == 0 {
                let _ = write!(d, "M{px:.2},{py:.2}");
            } else {
                let _ = write!(d, " L{px:.2},{py:.2}");
            }
        }
        d
    };

    if options.show_hill {
        let d = build_path(|cp| cp.simple_hill);
        writeln!(
            svg,
            "<path d=\"{d}\" fill=\"none\" stroke=\"#d97706\" stroke-width=\"2\" stroke-dasharray=\"6 4\"/>"
        )
        .ok();
    }
    if options.show_quad {
        let d = build_path(|cp| cp.williamson_quad);
        writeln!(
            svg,
            "<path d=\"{d}\" fill=\"none\" stroke=\"#2563eb\" stroke-width=\"2\" stroke-dasharray=\"3 3\"/>"
        )
        .ok();
    }
    if options.show_quad_hill {
        let d = build_path(|cp| cp.quad_hill);
        writeln!(
            svg,
            "<path d=\"{d}\" fill=\"none\" stroke=\"#0f766e\" stroke-width=\"2.6\"/>"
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
                "<circle cx=\"{px:.2}\" cy=\"{py:.2}\" r=\"3\" fill=\"#d97706\" fill-opacity=\"0.8\"/>"
            )
            .ok();
        }
        if options.show_quad {
            let py = map_res_y(report.williamson_quad.points[i].residual / y_scale);
            writeln!(
                svg,
                "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"5.5\" height=\"5.5\" fill=\"#2563eb\" fill-opacity=\"0.85\"/>",
                px - 2.75,
                py - 2.75
            )
            .ok();
        }
        if options.show_quad_hill {
            let py = map_res_y(report.quad_hill.points[i].residual / y_scale);
            writeln!(
                svg,
                "<line x1=\"{px:.2}\" y1=\"{zero_res_y:.2}\" x2=\"{px:.2}\" y2=\"{py:.2}\" stroke=\"#0f766e\" stroke-width=\"1.4\"/>"
            )
            .ok();
            writeln!(
                svg,
                "<circle cx=\"{px:.2}\" cy=\"{py:.2}\" r=\"3.8\" fill=\"#0f766e\" stroke=\"#ffffff\" stroke-width=\"1\"/>"
            )
            .ok();
        }

        let obs_y = map_top_y(report.quad_hill.points[i].delta_obs / y_scale);
        writeln!(
            svg,
            "<circle cx=\"{px:.2}\" cy=\"{obs_y:.2}\" r=\"4.5\" fill=\"#0f172a\" stroke=\"#ffffff\" stroke-width=\"1.5\"/>"
        )
        .ok();
    }

    let leg_x = left + plot_w - 220.0;
    let leg_y = top_y1 - 92.0;
    writeln!(
        svg,
        "<rect x=\"{leg_x:.2}\" y=\"{leg_y:.2}\" width=\"208\" height=\"80\" rx=\"4\" fill=\"#ffffff\" fill-opacity=\"0.92\" stroke=\"#cbd5e1\"/>"
    )
    .ok();
    writeln!(
        svg,
        "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"4\" fill=\"#0f172a\"/><text class=\"legend\" x=\"{:.2}\" y=\"{:.2}\">Observed Data</text>",
        leg_x + 18.0,
        leg_y + 18.0,
        leg_x + 34.0,
        leg_y + 22.0
    )
    .ok();
    writeln!(
        svg,
        "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"#0f766e\" stroke-width=\"2.6\"/><text class=\"legend\" x=\"{:.2}\" y=\"{:.2}\">Quad + Hill (n = {:.2})</text>",
        leg_x + 10.0,
        leg_y + 36.0,
        leg_x + 26.0,
        leg_y + 36.0,
        leg_x + 34.0,
        leg_y + 40.0,
        report.quad_hill.hill_n.value
    )
    .ok();
    writeln!(
        svg,
        "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"#2563eb\" stroke-width=\"2\" stroke-dasharray=\"3 3\"/><text class=\"legend\" x=\"{:.2}\" y=\"{:.2}\">1:1 Quad (n = 1)</text>",
        leg_x + 10.0,
        leg_y + 53.0,
        leg_x + 26.0,
        leg_y + 53.0,
        leg_x + 34.0,
        leg_y + 57.0
    )
    .ok();
    writeln!(
        svg,
        "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"#d97706\" stroke-width=\"2\" stroke-dasharray=\"6 4\"/><text class=\"legend\" x=\"{:.2}\" y=\"{:.2}\">Simple Hill (n = {:.2})</text>",
        leg_x + 10.0,
        leg_y + 70.0,
        leg_x + 26.0,
        leg_y + 70.0,
        leg_x + 34.0,
        leg_y + 74.0,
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
        res_y1 + 42.0,
        escape_xml(&report.unit)
    )
    .ok();
    writeln!(
        svg,
        "<text class=\"label\" transform=\"translate(22 {:.2}) rotate(-90)\" text-anchor=\"middle\">{}</text>",
        top_y0 + top_h * 0.5,
        escape_xml(y_axis_label)
    )
    .ok();
    writeln!(
        svg,
        "<text class=\"label\" transform=\"translate(22 {:.2}) rotate(-90)\" text-anchor=\"middle\">{res_axis_label}</text>",
        res_y0 + res_h * 0.5
    )
    .ok();

    svg.push_str("</svg>\n");
    Ok(svg)
}

/// Publication-grade single or dual-curve SVG renderer with synchronized residuals
/// and optional `R / R_max` normalization.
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

    let width = 880.0_f64;
    let height = 604.0_f64;
    let left = 78.0_f64;
    let right = 34.0_f64;
    let plot_w = width - left - right;

    let top_y0 = 70.0_f64;
    let top_h = 294.0_f64;
    let top_y1 = top_y0 + top_h;

    let res_y0 = 398.0_f64;
    let res_h = 138.0_f64;
    let res_y1 = res_y0 + res_h;

    let max_x_linear = (sampled.max_conc * 1.05).max(sampled.min_pos_conc * 1.1);
    let log_min = (sampled.min_pos_conc * 0.45).max(1e-12);
    let log_max = (sampled.max_conc * 1.2).max(log_min * 10.0);
    let break_lane_w = if options.log_x && sampled.has_zero_point {
        54.0
    } else {
        0.0
    };
    let x_zero_px = left + 22.0;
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

    let res_bound = max_abs_res * 1.24;
    let map_res_y =
        |r: f64| -> f64 { res_y1 - ((r + res_bound) / (2.0 * res_bound)).clamp(0.0, 1.0) * res_h };

    // Palette: Curve #1 Teal, Curve #2 Coral
    let curve_colors = ["#0f766e", "#d9480f"];
    let curve_secondary = ["#0d9488", "#ea580c"];

    let c1 = &comparison.curves[0];
    let c2 = &comparison.curves[1];

    let title_text = options.title.clone().unwrap_or_else(|| {
        format!(
            "Saturation-Binding Comparison: #1 {} vs #2 {}",
            c1.label, c2.label
        )
    });

    let subtitle_text = if let Some(metrics) = &comparison.comparison {
        let ratio_str = if metrics.same_unit {
            format!("Kd(#2/#1) = {:.2}x", metrics.kd_ratio_2_over_1)
        } else {
            format!("Units differ ({} vs {})", metrics.unit_1, metrics.unit_2)
        };
        format!(
            "#1 Kd = {} {} (n={:.2}) | #2 Kd = {} {} (n={:.2}) | {} | dn = {:+.2}",
            format_significant(c1.report.quad_hill.kd.value, 3),
            c1.report.unit,
            c1.report.quad_hill.hill_n.value,
            format_significant(c2.report.quad_hill.kd.value, 3),
            c2.report.unit,
            c2.report.quad_hill.hill_n.value,
            ratio_str,
            metrics.delta_hill_n
        )
    } else {
        format!("Schema v{SCHEMA_VERSION}")
    };

    let mut svg = String::with_capacity(24_576);
    writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" width=\"{width}\" height=\"{height}\" role=\"img\" aria-label=\"Saturation-Binding Multi-Curve Isotherm Comparison and Residuals\">"
    )
    .ok();
    writeln!(
        svg,
        "<style>\
         .bg{{fill:#ffffff;}}\
         .panel{{fill:#f8fafc;stroke:#cbd5e1;stroke-width:1;}}\
         .grid{{stroke:#e2e8f0;stroke-width:1;}}\
         .zero-line{{stroke:#94a3b8;stroke-width:1;stroke-dasharray:4 4;}}\
         .title{{font:600 15px -apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;fill:#0f172a;}}\
         .subtitle{{font:400 11px 'SFMono-Regular',Menlo,Consolas,monospace;fill:#475569;}}\
         .tick{{font:400 11px 'SFMono-Regular',Menlo,Consolas,monospace;fill:#475569;}}\
         .label{{font:600 12px -apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;fill:#1e293b;}}\
         .legend{{font:500 10.5px -apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;fill:#1e293b;}}\
         </style>"
    )
    .ok();

    writeln!(
        svg,
        "<rect class=\"bg\" x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\"/>"
    )
    .ok();
    writeln!(
        svg,
        "<text class=\"title\" x=\"{left}\" y=\"26\">{}</text>",
        escape_xml(&title_text)
    )
    .ok();
    writeln!(
        svg,
        "<text class=\"subtitle\" x=\"{left}\" y=\"46\">{}</text>",
        escape_xml(&subtitle_text)
    )
    .ok();

    writeln!(
        svg,
        "<rect class=\"panel\" x=\"{left}\" y=\"{top_y0}\" width=\"{plot_w}\" height=\"{top_h}\" rx=\"4\"/>"
    )
    .ok();
    writeln!(
        svg,
        "<rect class=\"panel\" x=\"{left}\" y=\"{res_y0}\" width=\"{plot_w}\" height=\"{res_h}\" rx=\"4\"/>"
    )
    .ok();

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
            "<text class=\"tick\" x=\"{:.2}\" y=\"{:.2}\" text-anchor=\"end\">{}</text>",
            left - 8.0,
            py + 4.0,
            escape_xml(&format_tick(yt))
        )
        .ok();
    }

    for yt in [-res_bound * 0.75, 0.0, res_bound * 0.75] {
        let py = map_res_y(yt);
        let cls = if yt == 0.0 { "zero-line" } else { "grid" };
        writeln!(
            svg,
            "<line class=\"{cls}\" x1=\"{left}\" y1=\"{py:.2}\" x2=\"{:.2}\" y2=\"{py:.2}\"/>",
            left + plot_w
        )
        .ok();
        writeln!(
            svg,
            "<text class=\"tick\" x=\"{:.2}\" y=\"{:.2}\" text-anchor=\"end\">{}</text>",
            left - 8.0,
            py + 4.0,
            escape_xml(&format_tick(yt))
        )
        .ok();
    }

    if options.log_x {
        if sampled.has_zero_point {
            writeln!(
                svg,
                "<line class=\"grid\" x1=\"{x_zero_px:.2}\" y1=\"{top_y0}\" x2=\"{x_zero_px:.2}\" y2=\"{top_y1}\"/>"
            )
            .ok();
            writeln!(
                svg,
                "<line class=\"grid\" x1=\"{x_zero_px:.2}\" y1=\"{res_y0}\" x2=\"{x_zero_px:.2}\" y2=\"{res_y1}\"/>"
            )
            .ok();
            writeln!(
                svg,
                "<text class=\"tick\" x=\"{x_zero_px:.2}\" y=\"{:.2}\" text-anchor=\"middle\">0</text>",
                res_y1 + 18.0
            )
            .ok();
            let brk = x_pos_start - 8.0;
            writeln!(
                svg,
                "<text class=\"tick\" x=\"{brk:.2}\" y=\"{:.2}\" text-anchor=\"middle\">//</text>",
                res_y1 + 18.0
            )
            .ok();
        }
        for xt in log_ticks(log_min, log_max) {
            let px = map_x(xt);
            writeln!(
                svg,
                "<line class=\"grid\" x1=\"{px:.2}\" y1=\"{top_y0}\" x2=\"{px:.2}\" y2=\"{top_y1}\"/>"
            )
            .ok();
            writeln!(
                svg,
                "<line class=\"grid\" x1=\"{px:.2}\" y1=\"{res_y0}\" x2=\"{px:.2}\" y2=\"{res_y1}\"/>"
            )
            .ok();
            writeln!(
                svg,
                "<text class=\"tick\" x=\"{px:.2}\" y=\"{:.2}\" text-anchor=\"middle\">{}</text>",
                res_y1 + 18.0,
                escape_xml(&format_tick(xt))
            )
            .ok();
        }
    } else {
        for xt in nice_ticks(0.0, max_x_linear, 6) {
            let px = map_x(xt);
            writeln!(
                svg,
                "<line class=\"grid\" x1=\"{px:.2}\" y1=\"{top_y0}\" x2=\"{px:.2}\" y2=\"{top_y1}\"/>"
            )
            .ok();
            writeln!(
                svg,
                "<line class=\"grid\" x1=\"{px:.2}\" y1=\"{res_y0}\" x2=\"{px:.2}\" y2=\"{res_y1}\"/>"
            )
            .ok();
            writeln!(
                svg,
                "<text class=\"tick\" x=\"{px:.2}\" y=\"{:.2}\" text-anchor=\"middle\">{}</text>",
                res_y1 + 18.0,
                escape_xml(&format_tick(xt))
            )
            .ok();
        }
    }

    if options.normalized {
        let sat_y = map_top_y(1.0);
        writeln!(
            svg,
            "<line stroke=\"#64748b\" stroke-opacity=\"0.4\" stroke-width=\"1\" stroke-dasharray=\"3 4\" x1=\"{left}\" y1=\"{sat_y:.2}\" x2=\"{:.2}\" y2=\"{sat_y:.2}\"/>",
            left + plot_w
        )
        .ok();
    }

    let zero_res_y = map_res_y(0.0);

    for (c_idx, entry) in comparison.curves.iter().enumerate() {
        let ys = scale_for(entry);
        let primary = curve_colors[c_idx % curve_colors.len()];
        let secondary = curve_secondary[c_idx % curve_secondary.len()];
        let curve_pts: &[CurvePoint] = if options.log_x {
            &sampled.curves[c_idx].samples.log_x
        } else {
            &sampled.curves[c_idx].samples.linear
        };

        let build_path = |extract: fn(&CurvePoint) -> f64| -> String {
            let mut d = String::new();
            for (i, cp) in curve_pts.iter().enumerate() {
                let px = map_x(cp.ligand_total);
                let py = map_top_y(extract(cp) / ys);
                if i == 0 {
                    let _ = write!(d, "M{px:.2},{py:.2}");
                } else {
                    let _ = write!(d, " L{px:.2},{py:.2}");
                }
            }
            d
        };

        if options.show_hill {
            let d = build_path(|cp| cp.simple_hill);
            writeln!(
                svg,
                "<path d=\"{d}\" fill=\"none\" stroke=\"{secondary}\" stroke-opacity=\"0.7\" stroke-width=\"1.8\" stroke-dasharray=\"6 4\"/>"
            )
            .ok();
        }
        if options.show_quad {
            let d = build_path(|cp| cp.williamson_quad);
            writeln!(
                svg,
                "<path d=\"{d}\" fill=\"none\" stroke=\"{secondary}\" stroke-opacity=\"0.85\" stroke-width=\"1.9\" stroke-dasharray=\"2.5 3\"/>"
            )
            .ok();
        }
        if options.show_quad_hill {
            let d = build_path(|cp| cp.quad_hill);
            writeln!(
                svg,
                "<path d=\"{d}\" fill=\"none\" stroke=\"{primary}\" stroke-width=\"2.6\"/>"
            )
            .ok();
        }

        let r = &entry.report;
        let is_diamond = c_idx == 1;
        for pt in &r.quad_hill.points {
            let px = map_x(pt.ligand_total);

            if options.show_quad_hill {
                let py = map_res_y(pt.residual / ys);
                writeln!(
                    svg,
                    "<line x1=\"{px:.2}\" y1=\"{zero_res_y:.2}\" x2=\"{px:.2}\" y2=\"{py:.2}\" stroke=\"{primary}\" stroke-opacity=\"0.75\" stroke-width=\"1.3\"/>"
                )
                .ok();
                if is_diamond {
                    writeln!(
                        svg,
                        "<polygon points=\"{}\" fill=\"{primary}\" stroke=\"#ffffff\" stroke-width=\"1\"/>",
                        diamond_points(px, py, 4.4)
                    )
                    .ok();
                } else {
                    writeln!(
                        svg,
                        "<circle cx=\"{px:.2}\" cy=\"{py:.2}\" r=\"3.6\" fill=\"{primary}\" stroke=\"#ffffff\" stroke-width=\"1\"/>"
                    )
                    .ok();
                }
            }

            let obs_y = map_top_y(pt.delta_obs / ys);
            if is_diamond {
                writeln!(
                    svg,
                    "<polygon points=\"{}\" fill=\"{primary}\" stroke=\"#ffffff\" stroke-width=\"1.4\"/>",
                    diamond_points(px, obs_y, 5.4)
                )
                .ok();
            } else {
                writeln!(
                    svg,
                    "<circle cx=\"{px:.2}\" cy=\"{obs_y:.2}\" r=\"4.5\" fill=\"{primary}\" stroke=\"#ffffff\" stroke-width=\"1.4\"/>"
                )
                .ok();
            }
        }
    }

    // Legend box (bottom right of top panel)
    let leg_w = 278.0;
    let leg_h = 84.0;
    let leg_x = left + plot_w - leg_w - 10.0;
    let leg_y = top_y1 - leg_h - 10.0;
    writeln!(
        svg,
        "<rect x=\"{leg_x:.2}\" y=\"{leg_y:.2}\" width=\"{leg_w:.2}\" height=\"{leg_h:.2}\" rx=\"4\" fill=\"#ffffff\" fill-opacity=\"0.93\" stroke=\"#cbd5e1\"/>"
    )
    .ok();
    writeln!(
        svg,
        "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"4.2\" fill=\"{}\"/><text class=\"legend\" x=\"{:.2}\" y=\"{:.2}\">#1 {} (n={:.2})</text>",
        leg_x + 16.0,
        leg_y + 18.0,
        curve_colors[0],
        leg_x + 30.0,
        leg_y + 22.0,
        escape_xml(&c1.label),
        c1.report.quad_hill.hill_n.value
    )
    .ok();
    writeln!(
        svg,
        "<polygon points=\"{}\" fill=\"{}\"/><text class=\"legend\" x=\"{:.2}\" y=\"{:.2}\">#2 {} (n={:.2})</text>",
        diamond_points(leg_x + 16.0, leg_y + 38.0, 4.8),
        curve_colors[1],
        leg_x + 30.0,
        leg_y + 42.0,
        escape_xml(&c2.label),
        c2.report.quad_hill.hill_n.value
    )
    .ok();
    writeln!(
        svg,
        "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"#334155\" stroke-width=\"2.4\"/><text class=\"legend\" x=\"{:.2}\" y=\"{:.2}\">Quad+Hill</text>\
         <line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"#334155\" stroke-width=\"1.8\" stroke-dasharray=\"2.5 3\"/><text class=\"legend\" x=\"{:.2}\" y=\"{:.2}\">Quad(1)</text>\
         <line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"#334155\" stroke-width=\"1.8\" stroke-dasharray=\"6 4\"/><text class=\"legend\" x=\"{:.2}\" y=\"{:.2}\">Hill</text>",
        leg_x + 10.0,
        leg_y + 64.0,
        leg_x + 28.0,
        leg_y + 64.0,
        leg_x + 33.0,
        leg_y + 68.0,
        leg_x + 100.0,
        leg_y + 64.0,
        leg_x + 118.0,
        leg_y + 64.0,
        leg_x + 123.0,
        leg_y + 68.0,
        leg_x + 184.0,
        leg_y + 64.0,
        leg_x + 202.0,
        leg_y + 64.0,
        leg_x + 207.0,
        leg_y + 68.0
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
        res_y1 + 42.0,
        escape_xml(&x_unit)
    )
    .ok();
    writeln!(
        svg,
        "<text class=\"label\" transform=\"translate(22 {:.2}) rotate(-90)\" text-anchor=\"middle\">{}</text>",
        top_y0 + top_h * 0.5,
        escape_xml(y_axis_label)
    )
    .ok();
    writeln!(
        svg,
        "<text class=\"label\" transform=\"translate(22 {:.2}) rotate(-90)\" text-anchor=\"middle\">{res_axis_label}</text>",
        res_y0 + res_h * 0.5
    )
    .ok();

    svg.push_str("</svg>\n");
    Ok(svg)
}
