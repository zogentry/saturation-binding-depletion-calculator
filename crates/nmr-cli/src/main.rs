#![forbid(unsafe_code)]
#![deny(clippy::all)]

use nmr_core::{
    fit_all_models, fit_comparison, format_significant, get_comparison_preset, get_preset,
    list_comparison_presets, list_presets, render_comparison_svg, render_svg, ComparisonInput,
    ComparisonReport, FitConfig, FitReport, ModelFitResult, SvgOptions, TitrationInput,
};
use serde_json::Value;
use std::env;
use std::fs;
use std::io::{self, Read};
use std::process;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OutputFormat {
    Json,
    Markdown,
    Table,
}

fn parse_json_payload(text: &str) -> Result<(TitrationInput, FitConfig), String> {
    let val: Value =
        serde_json::from_str(text).map_err(|err| format!("Invalid JSON input: {err}"))?;
    let obj = val
        .as_object()
        .ok_or_else(|| "JSON payload must be an object.".to_owned())?;

    let config: FitConfig = match obj.get("config") {
        Some(cfg_val) => serde_json::from_value(cfg_val.clone()).map_err(|err| err.to_string())?,
        None => FitConfig::default(),
    };

    if let Some(titration_val) = obj.get("titration") {
        let titration: TitrationInput =
            serde_json::from_value(titration_val.clone()).map_err(|err| err.to_string())?;
        return Ok((titration, config));
    }

    let titration: TitrationInput = serde_json::from_value(val).map_err(|err| err.to_string())?;
    Ok((titration, config))
}

fn parse_comparison_payload(text: &str) -> Result<(ComparisonInput, FitConfig), String> {
    let val: Value =
        serde_json::from_str(text).map_err(|err| format!("Invalid JSON input: {err}"))?;
    let obj = val
        .as_object()
        .ok_or_else(|| "Comparison JSON payload must be an object.".to_owned())?;

    let config: FitConfig = match obj.get("config") {
        Some(cfg_val) => serde_json::from_value(cfg_val.clone()).map_err(|err| err.to_string())?,
        None => FitConfig::default(),
    };

    if let Some(cmp_val) = obj.get("comparison") {
        let cmp: ComparisonInput =
            serde_json::from_value(cmp_val.clone()).map_err(|err| err.to_string())?;
        return Ok((cmp, config));
    }

    let cmp: ComparisonInput = serde_json::from_value(val).map_err(|err| err.to_string())?;
    Ok((cmp, config))
}

fn print_help() {
    println!(
        "\
nmr-fit {} — Saturation-Binding Assay Ligand-Depletion Calculator CLI

USAGE:
  nmr-fit --preset <id> [OPTIONS]
  nmr-fit --input <file.json> [OPTIONS]
  nmr-fit --csv <file.csv> --pt <conc> [OPTIONS]
  nmr-fit --stdin [OPTIONS]
  nmr-fit --compare-preset <id> [OPTIONS]
  nmr-fit --compare-input <file.json> [OPTIONS]
  nmr-fit --compare-stdin [OPTIONS]
  nmr-fit --list-presets [--format json|markdown|table]
  nmr-fit --list-comparison-presets [--format json|markdown|table]

OPTIONS:
  --preset <id>                  Fit a synthetic mock preset (mock-1 .. mock-6)
  --input <file.json>            Load single TitrationInput JSON payload
  --csv <file.csv>               Load two-column CSV/TSV ([L]_t, signal)
  --pt <conc>                    Total target concentration [P]_t for --csv
  --unit <label>                 Concentration unit label for --csv (default: µM)
  --stdin                        Read single-curve JSON payload from stdin
  --compare-preset <id>          Fit a 2-curve comparison preset (e.g. depletion-vs-aggregation)
  --compare-input <file.json>    Load ComparisonInput JSON payload (1 or 2 indexed curves)
  --compare-stdin                Read ComparisonInput JSON payload from stdin
  --format json|markdown|table   Output format (default: json)
  --svg <out.svg>                Export publication-grade SVG isotherm + residuals
  --log-x                        Use logarithmic ligand axis in exported SVG
  --normalized                   Normalize R / R_max in exported SVG
  --list-presets                 List built-in synthetic mock curves and exit
  --list-comparison-presets      List built-in 2-curve comparison pairs and exit
  -h, --help                     Show this help message
  -V, --version                  Show version",
        env!("CARGO_PKG_VERSION")
    );
}

fn parse_csv_titration(
    content: &str,
    protein_conc: f64,
    unit: &str,
) -> Result<TitrationInput, String> {
    let mut concs = Vec::new();
    let mut shifts = Vec::new();
    let mut saw_data_row = false;

    for (line_idx, raw_line) in content.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let tokens: Vec<&str> = if line.contains('\t') {
            line.split('\t')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect()
        } else if line.contains(',') {
            line.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect()
        } else {
            line.split_whitespace().collect()
        };

        if tokens.len() < 2 {
            return Err(format!(
                "Line {}: expected at least 2 columns ([L]_t and signal), found {}",
                line_idx + 1,
                tokens.len()
            ));
        }

        match (tokens[0].parse::<f64>(), tokens[1].parse::<f64>()) {
            (Ok(c), Ok(s)) => {
                saw_data_row = true;
                concs.push(c);
                shifts.push(s);
            }
            _ => {
                if !saw_data_row {
                    continue;
                }
                return Err(format!(
                    "Line {}: failed to parse numeric values from '{}' and '{}'",
                    line_idx + 1,
                    tokens[0],
                    tokens[1]
                ));
            }
        }
    }

    TitrationInput::try_new_with_unit(protein_conc, concs, shifts, unit).map_err(|e| e.to_string())
}

fn fmt_val_se(val: f64, se: Option<f64>, digits: usize) -> String {
    match se {
        Some(err) => format!(
            "{} ± {}",
            format_significant(val, digits),
            format_significant(err, 2)
        ),
        None => format_significant(val, digits),
    }
}

fn format_markdown(report: &FitReport) -> String {
    let models: [&ModelFitResult; 3] = [
        &report.simple_hill,
        &report.williamson_quad,
        &report.quad_hill,
    ];
    let mut out = String::new();
    out.push_str("# Saturation-Binding Ligand-Depletion Fit Summary\n\n");
    out.push_str(&format!(
        "- **[P]_t:** {} {}\n- **Titration points:** {} (`[L]_min = {} {}`, `[L]_max = {} {}`)\n- **Diagnostic:** {} — {}\n\n",
        format_significant(report.protein_conc, 4),
        report.unit,
        report.n_points,
        format_significant(report.min_pos_conc, 4),
        report.unit,
        format_significant(report.max_conc, 4),
        report.unit,
        report.diagnostic.badge,
        report.diagnostic.summary
    ));
    out.push_str(&format!(
        "| Model | R_max | K_d ({}) | Hill n | RMSE | R² | AICc | ΔAICc |\n",
        report.unit
    ));
    out.push_str("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n");
    for m in models {
        let aicc = m
            .aicc
            .map(|v| format!("{v:.2}"))
            .unwrap_or_else(|| "—".to_owned());
        let daicc = m
            .delta_aicc
            .map(|v| format!("{v:.2}"))
            .unwrap_or_else(|| "—".to_owned());
        out.push_str(&format!(
            "| {} | {} | {} | {} | {:.5} | {:.5} | {} | {} |\n",
            m.label,
            fmt_val_se(m.dmax.value, m.dmax.std_error, 4),
            fmt_val_se(m.kd.value, m.kd.std_error, 3),
            fmt_val_se(m.hill_n.value, m.hill_n.std_error, 3),
            m.rmse,
            m.r_squared,
            aicc,
            daicc
        ));
    }
    out
}

fn format_table(report: &FitReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Saturation-Binding Fit ([P]_t = {} {}, N = {}, [L]_min = {} {})\n",
        format_significant(report.protein_conc, 4),
        report.unit,
        report.n_points,
        format_significant(report.min_pos_conc, 4),
        report.unit
    ));
    out.push_str(&format!(
        "Diagnostic: [{}] {}\n\n",
        report.diagnostic.badge, report.diagnostic.summary
    ));
    out.push_str(&format!(
        "{:<22} {:>14} {:>16} {:>14} {:>9} {:>8} {:>9}\n",
        "Model",
        "R_max",
        format!("K_d ({})", report.unit),
        "Hill n",
        "RMSE",
        "R²",
        "AICc"
    ));
    out.push_str(&"-".repeat(98));
    out.push('\n');
    for m in [
        &report.simple_hill,
        &report.williamson_quad,
        &report.quad_hill,
    ] {
        let aicc = m
            .aicc
            .map(|v| format!("{v:.2}"))
            .unwrap_or_else(|| "—".to_owned());
        out.push_str(&format!(
            "{:<22} {:>14} {:>16} {:>14} {:>9.5} {:>8.5} {:>9}\n",
            m.label,
            fmt_val_se(m.dmax.value, m.dmax.std_error, 4),
            fmt_val_se(m.kd.value, m.kd.std_error, 3),
            fmt_val_se(m.hill_n.value, m.hill_n.std_error, 3),
            m.rmse,
            m.r_squared,
            aicc
        ));
    }
    out
}

fn format_comparison_markdown(cmp: &ComparisonReport) -> String {
    let mut out = String::new();
    out.push_str("# Saturation-Binding Multi-Curve Comparison Summary\n\n");
    for c in &cmp.curves {
        out.push_str(&format!(
            "- **#{} {}** (`[P]_t = {} {}`, N = {}): **{}** — K_d = {} {}, n_corr = {:.2} (Simple Hill n = {:.2})\n",
            c.index,
            c.label,
            format_significant(c.report.protein_conc, 4),
            c.report.unit,
            c.report.n_points,
            c.report.diagnostic.badge,
            fmt_val_se(c.report.quad_hill.kd.value, c.report.quad_hill.kd.std_error, 3),
            c.report.unit,
            c.report.quad_hill.hill_n.value,
            c.report.simple_hill.hill_n.value
        ));
    }
    if let Some(m) = &cmp.comparison {
        let ratio = if m.same_unit {
            format!(
                "`K_d(#2/#1) = {:.2}×`, `ΔK_d = {:+.2} {}`",
                m.kd_ratio_2_over_1, m.delta_kd, m.unit_1
            )
        } else {
            format!("units differ (`{}` vs `{}`)", m.unit_1, m.unit_2)
        };
        out.push_str(&format!(
            "- **Comparison (#2 vs #1):** {ratio}, `Δn = {:+.2}`, `ΔR_max = {:+.4}`\n",
            m.delta_hill_n, m.delta_dmax
        ));
    }
    out.push_str(
        "\n| Curve | Model | R_max | K_d | Hill n | RMSE | R² | AICc | ΔAICc |\n\
         | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n",
    );
    for c in &cmp.curves {
        for m in [
            &c.report.simple_hill,
            &c.report.williamson_quad,
            &c.report.quad_hill,
        ] {
            let aicc = m
                .aicc
                .map(|v| format!("{v:.2}"))
                .unwrap_or_else(|| "—".to_owned());
            let daicc = m
                .delta_aicc
                .map(|v| format!("{v:.2}"))
                .unwrap_or_else(|| "—".to_owned());
            out.push_str(&format!(
                "| #{} {} | {} | {} | {} {} | {} | {:.5} | {:.5} | {} | {} |\n",
                c.index,
                c.label,
                m.label,
                fmt_val_se(m.dmax.value, m.dmax.std_error, 4),
                fmt_val_se(m.kd.value, m.kd.std_error, 3),
                c.report.unit,
                fmt_val_se(m.hill_n.value, m.hill_n.std_error, 3),
                m.rmse,
                m.r_squared,
                aicc,
                daicc
            ));
        }
    }
    out
}

fn format_comparison_table(cmp: &ComparisonReport) -> String {
    let mut out = String::new();
    out.push_str("Saturation-Binding Multi-Curve Comparison\n");
    if let Some(m) = &cmp.comparison {
        if m.same_unit {
            out.push_str(&format!(
                "Delta (#2 vs #1): Kd ratio = {:.2}x | dKd = {:+.2} {} | dn = {:+.2} | dR_max = {:+.4}\n",
                m.kd_ratio_2_over_1, m.delta_kd, m.unit_1, m.delta_hill_n, m.delta_dmax
            ));
        } else {
            out.push_str(&format!(
                "Delta (#2 vs #1): units differ ({} vs {}) | dn = {:+.2} | dR_max = {:+.4}\n",
                m.unit_1, m.unit_2, m.delta_hill_n, m.delta_dmax
            ));
        }
    }
    out.push('\n');
    for c in &cmp.curves {
        out.push_str(&format!("=== #{} {} ===\n", c.index, c.label));
        out.push_str(&format_table(&c.report));
        out.push('\n');
    }
    out
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        print_help();
        return Ok(());
    }

    let mut preset_id: Option<String> = None;
    let mut input_path: Option<String> = None;
    let mut csv_path: Option<String> = None;
    let mut pt_value: Option<f64> = None;
    let mut unit = "µM".to_owned();
    let mut use_stdin = false;
    let mut compare_preset_id: Option<String> = None;
    let mut compare_input_path: Option<String> = None;
    let mut use_compare_stdin = false;
    let mut format = OutputFormat::Json;
    let mut svg_out: Option<String> = None;
    let mut log_x = false;
    let mut normalized = false;
    let mut list_only = false;
    let mut list_compare_only = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            "-V" | "--version" => {
                println!("nmr-fit {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--list-presets" => {
                list_only = true;
            }
            "--list-comparison-presets" => {
                list_compare_only = true;
            }
            "--stdin" => {
                use_stdin = true;
            }
            "--compare-stdin" => {
                use_compare_stdin = true;
            }
            "--log-x" => {
                log_x = true;
            }
            "--normalized" => {
                normalized = true;
            }
            "--preset" => {
                i += 1;
                preset_id = Some(args.get(i).ok_or("Missing value for --preset")?.clone());
            }
            "--input" => {
                i += 1;
                input_path = Some(args.get(i).ok_or("Missing value for --input")?.clone());
            }
            "--compare-preset" => {
                i += 1;
                compare_preset_id = Some(
                    args.get(i)
                        .ok_or("Missing value for --compare-preset")?
                        .clone(),
                );
            }
            "--compare-input" => {
                i += 1;
                compare_input_path = Some(
                    args.get(i)
                        .ok_or("Missing value for --compare-input")?
                        .clone(),
                );
            }
            "--csv" => {
                i += 1;
                csv_path = Some(args.get(i).ok_or("Missing value for --csv")?.clone());
            }
            "--pt" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --pt")?;
                let val: f64 = raw
                    .parse()
                    .map_err(|_| format!("Invalid numeric value for --pt: '{raw}'"))?;
                pt_value = Some(val);
            }
            "--unit" => {
                i += 1;
                unit = args.get(i).ok_or("Missing value for --unit")?.clone();
            }
            "--format" => {
                i += 1;
                let fmt = args.get(i).ok_or("Missing value for --format")?;
                format = match fmt.as_str() {
                    "json" => OutputFormat::Json,
                    "markdown" | "md" => OutputFormat::Markdown,
                    "table" => OutputFormat::Table,
                    other => return Err(format!("Unsupported --format '{other}'")),
                };
            }
            "--svg" => {
                i += 1;
                svg_out = Some(args.get(i).ok_or("Missing value for --svg")?.clone());
            }
            other => {
                return Err(format!(
                    "Unknown argument: '{other}'. Use --help for usage."
                ));
            }
        }
        i += 1;
    }

    if list_only {
        let presets = list_presets();
        match format {
            OutputFormat::Json => {
                let json = serde_json::to_string_pretty(&presets).map_err(|e| e.to_string())?;
                println!("{json}");
            }
            OutputFormat::Markdown => {
                println!(
                    "| ID | Name | Subtitle | [P]_t | Points |\n| --- | --- | --- | ---: | ---: |"
                );
                for p in presets {
                    println!(
                        "| `{}` | {} | {} | {} {} | {} |",
                        p.id,
                        p.name,
                        p.subtitle,
                        p.protein_conc_um,
                        p.unit,
                        p.ligand_concs_um.len()
                    );
                }
            }
            OutputFormat::Table => {
                for p in presets {
                    println!("{:<10} {:<24} {}", p.id, p.name, p.subtitle);
                }
            }
        }
        return Ok(());
    }

    if list_compare_only {
        let pairs = list_comparison_presets();
        match format {
            OutputFormat::Json => {
                let json = serde_json::to_string_pretty(&pairs).map_err(|e| e.to_string())?;
                println!("{json}");
            }
            OutputFormat::Markdown => {
                println!("| ID | Name | Curves | Subtitle |\n| --- | --- | ---: | --- |");
                for p in pairs {
                    println!(
                        "| `{}` | {} | {} | {} |",
                        p.id,
                        p.name,
                        p.curves.len(),
                        p.subtitle
                    );
                }
            }
            OutputFormat::Table => {
                for p in pairs {
                    println!("{:<26} {:<24} {}", p.id, p.name, p.subtitle);
                }
            }
        }
        return Ok(());
    }

    let single_sources = usize::from(preset_id.is_some())
        + usize::from(input_path.is_some())
        + usize::from(csv_path.is_some())
        + usize::from(use_stdin);
    let compare_sources = usize::from(compare_preset_id.is_some())
        + usize::from(compare_input_path.is_some())
        + usize::from(use_compare_stdin);

    if single_sources + compare_sources != 1 {
        return Err(
            "Specify exactly one input source: --preset, --input, --csv, --stdin, --compare-preset, --compare-input, or --compare-stdin."
                .to_owned(),
        );
    }

    if compare_sources == 1 {
        let (cmp_input, config) = if let Some(id) = compare_preset_id {
            let preset = get_comparison_preset(&id).ok_or_else(|| {
                format!("Unknown comparison preset '{id}'. Use --list-comparison-presets to see valid IDs.")
            })?;
            let inp = preset.to_comparison_input().map_err(|e| e.to_string())?;
            (inp, FitConfig::default())
        } else if let Some(path) = compare_input_path {
            let text = fs::read_to_string(&path)
                .map_err(|e| format!("Failed to read comparison file '{path}': {e}"))?;
            parse_comparison_payload(&text)
                .map_err(|e| format!("Invalid comparison input in '{path}': {e}"))?
        } else {
            let mut buf = String::new();
            io::stdin()
                .read_to_string(&mut buf)
                .map_err(|e| format!("Failed to read from stdin: {e}"))?;
            parse_comparison_payload(&buf)?
        };

        let report = fit_comparison(&cmp_input, &config).map_err(|e| e.to_string())?;

        if let Some(svg_path) = svg_out {
            let opts = SvgOptions {
                log_x,
                normalized,
                ..SvgOptions::default()
            };
            let svg = render_comparison_svg(&report, &config, &opts).map_err(|e| e.to_string())?;
            fs::write(&svg_path, svg)
                .map_err(|e| format!("Failed to write SVG to '{svg_path}': {e}"))?;
        }

        match format {
            OutputFormat::Json => {
                let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
                println!("{json}");
            }
            OutputFormat::Markdown => {
                print!("{}", format_comparison_markdown(&report));
            }
            OutputFormat::Table => {
                print!("{}", format_comparison_table(&report));
            }
        }
        return Ok(());
    }

    let (titration, config) = if let Some(id) = preset_id {
        let preset = get_preset(&id).ok_or_else(|| {
            format!("Unknown preset '{id}'. Use --list-presets to see valid IDs.")
        })?;
        let input = preset.to_titration_input().map_err(|e| e.to_string())?;
        (input, FitConfig::default())
    } else if let Some(path) = input_path {
        let text = fs::read_to_string(&path)
            .map_err(|e| format!("Failed to read input file '{path}': {e}"))?;
        parse_json_payload(&text).map_err(|e| format!("Invalid input in '{path}': {e}"))?
    } else if let Some(path) = csv_path {
        let pt = pt_value.ok_or("--csv requires --pt <protein_conc>")?;
        let text = fs::read_to_string(&path)
            .map_err(|e| format!("Failed to read CSV file '{path}': {e}"))?;
        let input = parse_csv_titration(&text, pt, &unit)?;
        (input, FitConfig::default())
    } else {
        let mut buf = String::new();
        io::stdin()
            .read_to_string(&mut buf)
            .map_err(|e| format!("Failed to read from stdin: {e}"))?;
        parse_json_payload(&buf)?
    };

    let report = fit_all_models(&titration, &config).map_err(|e| e.to_string())?;

    if let Some(svg_path) = svg_out {
        let opts = SvgOptions {
            log_x,
            normalized,
            ..SvgOptions::default()
        };
        let svg = render_svg(&report, &config, &opts).map_err(|e| e.to_string())?;
        fs::write(&svg_path, svg)
            .map_err(|e| format!("Failed to write SVG to '{svg_path}': {e}"))?;
    }

    match format {
        OutputFormat::Json => {
            let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
            println!("{json}");
        }
        OutputFormat::Markdown => {
            print!("{}", format_markdown(&report));
        }
        OutputFormat::Table => {
            print!("{}", format_table(&report));
        }
    }

    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("Error: {err}");
        process::exit(1);
    }
}
