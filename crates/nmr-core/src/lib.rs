#![forbid(unsafe_code)]
#![deny(clippy::all)]

pub mod fitting;
pub mod models;
pub mod presets;
pub mod svg;

pub use fitting::{
    fit_all_models, fit_comparison, fit_hill, fit_quad, fit_quad_hill, format_significant,
    hill_fraction, interpret_fit, quad_hill_predict, sample_comparison_curves, sample_curves,
    simple_hill, solve_lfree, t_critical_95, williamson_quad,
};
pub use models::{
    ComparisonCurveSamples, ComparisonInput, ComparisonMetrics, ComparisonPreset, ComparisonReport,
    CurvePoint, CurveSamples, DiagnosticSeverity, DiagnosticSummary, FitConfig, FitReport,
    IndexedCurveSamples, IndexedFitReport, IndexedTitrationInput, ModelFitResult, ModelName,
    ParameterEstimate, PointDiagnostic, PresetDataset, TitrationInput, ValidationError,
    SCHEMA_VERSION,
};
pub use presets::{get_comparison_preset, get_preset, list_comparison_presets, list_presets};
pub use svg::{render_comparison_svg, render_svg, SvgOptions};

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_quad_data(pt: f64, concs: &[f64], kd: f64, dmax: f64) -> (Vec<f64>, Vec<f64>) {
        let shifts = concs
            .iter()
            .map(|&lt| williamson_quad(lt, pt, kd, dmax))
            .collect();
        (concs.to_vec(), shifts)
    }

    #[test]
    fn williamson_quad_matches_exact_eq6_and_avoids_cancellation() {
        let pt = 50.0;
        let kd = 22.0;
        let dmax = 0.82;
        for &lt in &[0.0, 5.0, 25.0, 50.0, 150.0, 1000.0] {
            let fast = williamson_quad(lt, pt, kd, dmax);
            let b = pt + lt + kd;
            let raw = dmax * (b - (b * b - 4.0 * pt * lt).sqrt()) / (2.0 * pt);
            assert!(
                (fast - raw).abs() < 1e-13,
                "mismatch at lt={lt}: {fast} vs {raw}"
            );
        }
        let tiny = williamson_quad(1e-8, 50.0, 1e6, 1.0);
        let expected = 1e-8 / (50.0 + 1e6);
        assert!((tiny - expected).abs() / expected < 1e-6);
    }

    #[test]
    fn solve_lfree_satisfies_mass_balance_and_matches_quad_at_n1() {
        let cfg = FitConfig::default();
        let pt = 50.0;
        for &kd in &[0.01, 5.0, 25.0, 250.0] {
            for &n in &[0.6, 1.0, 1.5, 2.5] {
                for &lt in &[0.0, 10.0, 50.0, 150.0, 1000.0] {
                    let lf = solve_lfree(lt, pt, kd, n, cfg.lfree_tol, cfg.lfree_max_iter);
                    assert!(lf >= 0.0 && lf <= lt + 1e-15);
                    let residual = lf + pt * hill_fraction(lf, kd, n) - lt;
                    assert!(
                        residual.abs() <= 1e-11 * lt.max(1.0),
                        "mass balance residual too large: {residual}"
                    );
                }
            }
            for &lt in &[0.0, 15.0, 50.0, 250.0] {
                let qh = quad_hill_predict(lt, pt, kd, 1.0, 0.9, cfg.lfree_tol, cfg.lfree_max_iter);
                let q = williamson_quad(lt, pt, kd, 0.9);
                assert!((qh - q).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn validation_rejects_invalid_single_and_comparison_inputs() {
        assert!(TitrationInput::try_new(
            0.0,
            vec![0.0, 10.0, 50.0, 100.0],
            vec![0.0, 0.2, 0.5, 0.7]
        )
        .is_err());
        assert!(TitrationInput::try_new(
            -5.0,
            vec![0.0, 10.0, 50.0, 100.0],
            vec![0.0, 0.2, 0.5, 0.7]
        )
        .is_err());
        assert!(
            TitrationInput::try_new(50.0, vec![10.0, 50.0, 100.0], vec![0.2, 0.5, 0.7]).is_err()
        );
        assert!(
            TitrationInput::try_new(50.0, vec![0.0, 10.0, 50.0, 100.0], vec![0.0, 0.2, 0.5])
                .is_err()
        );
        assert!(TitrationInput::try_new(
            50.0,
            vec![0.0, 10.0, 10.0, 100.0],
            vec![0.0, 0.2, 0.21, 0.7]
        )
        .is_err());

        let valid = TitrationInput::try_new(
            50.0,
            vec![0.0, 25.0, 50.0, 100.0, 250.0],
            vec![0.0, 0.2, 0.4, 0.6, 0.75],
        )
        .unwrap();

        // 0-based index rejected
        assert!(IndexedTitrationInput::try_new(0, "Bad", valid.clone()).is_err());
        // empty label rejected
        assert!(IndexedTitrationInput::try_new(1, "   ", valid.clone()).is_err());
        // empty curves rejected
        assert!(ComparisonInput::try_new(vec![]).is_err());
        // non-consecutive indices rejected
        let c2_only = IndexedTitrationInput::try_new(2, "C2", valid.clone()).unwrap();
        assert!(ComparisonInput::try_new(vec![c2_only]).is_err());
        // 3 curves rejected
        let c1 = IndexedTitrationInput::try_new(1, "C1", valid.clone()).unwrap();
        let c2 = IndexedTitrationInput::try_new(2, "C2", valid.clone()).unwrap();
        let c3 = IndexedTitrationInput::try_new(3, "C3", valid).unwrap();
        assert!(ComparisonInput::try_new(vec![c1, c2, c3]).is_err());
    }

    #[test]
    fn recovers_ground_truth_and_respects_parsimony_on_pure_quad_data() {
        let pt = 50.0;
        let kd_true = 20.0;
        let dmax_true = 0.80;
        let concs = vec![0.0, 25.0, 50.0, 100.0, 200.0, 400.0, 1000.0];
        let (c, y) = synthetic_quad_data(pt, &concs, kd_true, dmax_true);
        let input = TitrationInput::try_new(pt, c, y).unwrap();
        let report = fit_all_models(&input, &FitConfig::default()).unwrap();

        assert!((report.williamson_quad.kd.value - kd_true).abs() < 1e-6);
        assert!((report.williamson_quad.dmax.value - dmax_true).abs() < 1e-6);
        assert!((report.quad_hill.kd.value - kd_true).abs() < 1e-4);
        assert!((report.quad_hill.hill_n.value - 1.0).abs() < 1e-4);
        assert!(report.simple_hill.hill_n.value > 1.30);
        assert_eq!(report.best_model, ModelName::WilliamsonQuad);
        assert_eq!(report.diagnostic.severity, DiagnosticSeverity::Clean);
    }

    #[test]
    fn synthetic_comparison_presets_verify_expected_biophysics_and_svg() {
        let cfg = FitConfig::default();

        let individual = list_presets();
        assert_eq!(individual.len(), 6);
        for (i, p) in individual.iter().enumerate() {
            assert_eq!(p.id, format!("mock-{}", i + 1));
            let inp = p.to_titration_input().unwrap();
            let rep = fit_all_models(&inp, &cfg).unwrap();
            assert!(
                rep.quad_hill.r_squared > 0.999,
                "{} R2={}",
                p.id,
                rep.quad_hill.r_squared
            );
            assert!(rep.quad_hill.kd.std_error.is_some());
            assert!(rep.quad_hill.dmax.std_error.is_some());
            assert!(rep.quad_hill.hill_n.std_error.is_some());
        }

        let pairs = list_comparison_presets();
        assert_eq!(pairs.len(), 3);
        assert_eq!(pairs[0].id, "depletion-vs-aggregation");
        assert_eq!(pairs[1].id, "protein-conc-control");
        assert_eq!(pairs[2].id, "tight-vs-weak-1to1");

        // Pair 1: True Potent 1:1 vs. Aggregator
        assert_eq!(pairs[0].name, "True Potent 1:1 vs. Aggregator");
        let p1_rep = fit_comparison(&pairs[0].to_comparison_input().unwrap(), &cfg).unwrap();
        assert_eq!(p1_rep.curves.len(), 2);
        let c1 = &p1_rep.curves[0].report;
        let c2 = &p1_rep.curves[1].report;
        assert!(
            c1.simple_hill.hill_n.value >= 1.75,
            "True Potent 1:1 Hit should inflate Simple Hill n >= 1.75, got {}",
            c1.simple_hill.hill_n.value
        );
        assert!(
            (0.95..=1.08).contains(&c1.quad_hill.hill_n.value),
            "True Potent 1:1 Hit Quad+Hill n should rescue to [0.95, 1.08], got {}",
            c1.quad_hill.hill_n.value
        );
        assert!(
            (c1.quad_hill.kd.value - 2.5).abs() < 0.35,
            "True Potent 1:1 Hit Quad+Hill Kd should recover ~2.5 uM, got {}",
            c1.quad_hill.kd.value
        );
        assert_eq!(c1.diagnostic.severity, DiagnosticSeverity::Clean);
        assert_eq!(c1.diagnostic.badge, "True 1:1 Hit — Rescued (n <= 1.15)");
        assert_eq!(
            c1.diagnostic.headline,
            "Apparent steepness is ligand depletion — potent true 1:1 binder"
        );

        assert!(
            c2.simple_hill.hill_n.value >= 1.9,
            "True Aggregator Simple Hill n should stay >= 1.9, got {}",
            c2.simple_hill.hill_n.value
        );
        assert!(
            c2.quad_hill.hill_n.value >= 1.85,
            "True Aggregator Quad+Hill n should stay >= 1.85, got {}",
            c2.quad_hill.hill_n.value
        );
        assert_eq!(c2.diagnostic.severity, DiagnosticSeverity::Risk);
        assert_eq!(
            c2.diagnostic.badge,
            "Likely False Positive / Aggregator (n > 1.50)"
        );
        assert_eq!(
            c2.diagnostic.headline,
            "Steep Hill slope persists after depletion correction — aggregation or cooperative artifact"
        );

        let m1 = p1_rep.comparison.as_ref().unwrap();
        assert!(m1.same_unit);
        assert!(
            m1.kd_ratio_2_over_1 > 18.0 && m1.kd_ratio_2_over_1 < 26.0,
            "Expected Kd ratio ~22x (55 / 2.5), got {}",
            m1.kd_ratio_2_over_1
        );
        assert!(m1.delta_hill_n > 0.85);

        // Pair 2: Protein Conc. Control (same true Kd = 35 uM at [P]_t = 20 vs 100 uM)
        let p2_rep = fit_comparison(&pairs[1].to_comparison_input().unwrap(), &cfg).unwrap();
        let low_pt = &p2_rep.curves[0].report;
        let high_pt = &p2_rep.curves[1].report;
        assert!((low_pt.williamson_quad.kd.value - 35.0).abs() < 2.5);
        assert!((high_pt.williamson_quad.kd.value - 35.0).abs() < 2.5);
        assert!(
            high_pt.simple_hill.kd.value > low_pt.simple_hill.kd.value * 1.4,
            "Simple Hill Kd should shift strongly with [P]_t"
        );
        assert_eq!(low_pt.diagnostic.severity, DiagnosticSeverity::Clean);
        assert_eq!(high_pt.diagnostic.severity, DiagnosticSeverity::Clean);

        // Pair 3: Tight vs Weak 1:1
        let p3_rep = fit_comparison(&pairs[2].to_comparison_input().unwrap(), &cfg).unwrap();
        let tight = &p3_rep.curves[0].report;
        let weak = &p3_rep.curves[1].report;
        assert!((tight.williamson_quad.kd.value - 18.0).abs() < 2.0);
        assert!((weak.williamson_quad.kd.value - 240.0).abs() < 10.0);
        assert_eq!(weak.diagnostic.badge, "Clean 1:1 Binding (n <= 1.15)");
        assert!(p3_rep.comparison.as_ref().unwrap().kd_ratio_2_over_1 > 10.0);

        // Shared sampling + raw & normalized SVG rendering
        let samples = sample_comparison_curves(&p1_rep, &cfg).unwrap();
        assert_eq!(samples.curves.len(), 2);
        assert_eq!(
            samples.curves[0].samples.linear.len(),
            samples.curves[1].samples.linear.len()
        );
        assert_eq!(
            samples.curves[0]
                .samples
                .linear
                .last()
                .unwrap()
                .ligand_total,
            samples.curves[1]
                .samples
                .linear
                .last()
                .unwrap()
                .ligand_total
        );

        for (log_x, normalized) in [(false, false), (true, false), (true, true)] {
            let opts = SvgOptions {
                log_x,
                normalized,
                ..SvgOptions::default()
            };
            let svg = render_comparison_svg(&p1_rep, &cfg, &opts).unwrap();
            assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>\n"));
            assert!(!svg.contains("NaN"));
            if normalized {
                assert!(svg.contains("Normalized Response R / R_max"));
            } else {
                assert!(svg.contains("Binding Response R (a.u.)"));
            }
        }

        let custom_svg = render_comparison_svg(
            &p1_rep,
            &cfg,
            &SvgOptions {
                signal_label: Some("Polarization ΔmP (mP)".to_owned()),
                ..SvgOptions::default()
            },
        )
        .unwrap();
        assert!(custom_svg.contains("Polarization ΔmP (mP)"));
    }

    #[test]
    fn scale_invariance_and_single_curve_comparison_report() {
        let cfg = FitConfig::default();
        let concs_um = vec![200.0, 50.0, 1000.0, 100.0, 400.0, 1500.0];
        let shifts: Vec<f64> = concs_um
            .iter()
            .map(|&lt| williamson_quad(lt, 50.0, 28.0, 0.78))
            .collect();
        let input_um = TitrationInput::try_new(50.0, concs_um.clone(), shifts.clone()).unwrap();
        let input_nm = TitrationInput::try_new_with_unit(
            50_000.0,
            concs_um.iter().map(|&c| c * 1000.0).collect(),
            shifts,
            "nM",
        )
        .unwrap();

        let rep_um = fit_all_models(&input_um, &cfg).unwrap();
        let rep_nm = fit_all_models(&input_nm, &cfg).unwrap();
        assert!((rep_nm.quad_hill.kd.value / 1000.0 - rep_um.quad_hill.kd.value).abs() < 1e-6);
        assert!((rep_nm.quad_hill.hill_n.value - rep_um.quad_hill.hill_n.value).abs() < 1e-6);

        let single_cmp = ComparisonInput::try_new(vec![IndexedTitrationInput::try_new(
            1,
            "Only Curve",
            input_um,
        )
        .unwrap()])
        .unwrap();
        let single_rep = fit_comparison(&single_cmp, &cfg).unwrap();
        assert_eq!(single_rep.curves.len(), 1);
        assert!(single_rep.comparison.is_none());
    }
}
