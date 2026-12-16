use crate::fitting::{quad_hill_predict, williamson_quad};
use crate::models::{ComparisonPreset, PresetDataset};

const HIT_TRIAGE_CONCS_10: [f64; 10] = [
    0.0, 12.5, 25.0, 40.0, 55.0, 80.0, 125.0, 250.0, 500.0, 1000.0,
];

const STD_CONCS_10: [f64; 10] = [
    0.0, 25.0, 50.0, 100.0, 200.0, 400.0, 600.0, 1000.0, 1500.0, 2000.0,
];

const CTRL_CONCS_9: [f64; 9] = [0.0, 15.0, 30.0, 60.0, 120.0, 250.0, 500.0, 1000.0, 1500.0];

fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

fn synth_quad_responses(concs: &[f64], pt: f64, kd: f64, dmax: f64, noise: &[f64]) -> Vec<f64> {
    concs
        .iter()
        .zip(noise.iter())
        .map(|(&lt, &eps)| {
            if lt <= 0.0 {
                0.0
            } else {
                round4((williamson_quad(lt, pt, kd, dmax) + eps).max(0.0))
            }
        })
        .collect()
}

fn synth_quad_hill_responses(
    concs: &[f64],
    pt: f64,
    kd: f64,
    hill_n: f64,
    dmax: f64,
    noise: &[f64],
) -> Vec<f64> {
    concs
        .iter()
        .zip(noise.iter())
        .map(|(&lt, &eps)| {
            if lt <= 0.0 {
                0.0
            } else {
                round4((quad_hill_predict(lt, pt, kd, hill_n, dmax, 1e-13, 120) + eps).max(0.0))
            }
        })
        .collect()
}

fn mock_1_true_potent_1to1() -> PresetDataset {
    let noise = [
        0.0, 0.0021, -0.0024, 0.0019, -0.0022, 0.0025, -0.0018, 0.0023, -0.0020, 0.0016,
    ];
    PresetDataset {
        id: "mock-1".to_owned(),
        name: "True Potent 1:1 Hit".to_owned(),
        subtitle: "Synthetic 1:1 ([P]_t = 50 µM, K_d = 2.5 µM, R_max = 0.85, n = 1.00)".to_owned(),
        protein_conc_um: 50.0,
        unit: "µM".to_owned(),
        ligand_concs_um: HIT_TRIAGE_CONCS_10.to_vec(),
        delta_shifts: synth_quad_responses(&HIT_TRIAGE_CONCS_10, 50.0, 2.5, 0.85, &noise),
    }
}

fn mock_2_true_aggregator() -> PresetDataset {
    let noise = [
        0.0, -0.0018, 0.0023, -0.0025, 0.0020, -0.0021, 0.0024, -0.0017, 0.0022, -0.0019,
    ];
    PresetDataset {
        id: "mock-2".to_owned(),
        name: "True Aggregator / False Pos.".to_owned(),
        subtitle: "Synthetic steep ([P]_t = 50 µM, K_d = 55 µM, R_max = 0.62, n = 2.00)".to_owned(),
        protein_conc_um: 50.0,
        unit: "µM".to_owned(),
        ligand_concs_um: HIT_TRIAGE_CONCS_10.to_vec(),
        delta_shifts: synth_quad_hill_responses(
            &HIT_TRIAGE_CONCS_10,
            50.0,
            55.0,
            2.00,
            0.62,
            &noise,
        ),
    }
}

fn mock_3_low_pt_control() -> PresetDataset {
    let noise = [
        0.0, 0.0019, -0.0024, 0.0021, -0.0018, 0.0026, -0.0022, 0.0017, -0.0020,
    ];
    PresetDataset {
        id: "mock-3".to_owned(),
        name: "Low [P]_t = 20 µM".to_owned(),
        subtitle: "Synthetic 1:1 control (K_d = 35 µM, R_max = 0.76)".to_owned(),
        protein_conc_um: 20.0,
        unit: "µM".to_owned(),
        ligand_concs_um: CTRL_CONCS_9.to_vec(),
        delta_shifts: synth_quad_responses(&CTRL_CONCS_9, 20.0, 35.0, 0.76, &noise),
    }
}

fn mock_4_high_pt_control() -> PresetDataset {
    let noise = [
        0.0, -0.0021, 0.0027, -0.0019, 0.0023, -0.0025, 0.0018, -0.0020, 0.0022,
    ];
    PresetDataset {
        id: "mock-4".to_owned(),
        name: "High [P]_t = 100 µM".to_owned(),
        subtitle: "Same 1:1 ligand (K_d = 35 µM, R_max = 0.76) under strong depletion".to_owned(),
        protein_conc_um: 100.0,
        unit: "µM".to_owned(),
        ligand_concs_um: CTRL_CONCS_9.to_vec(),
        delta_shifts: synth_quad_responses(&CTRL_CONCS_9, 100.0, 35.0, 0.76, &noise),
    }
}

fn mock_5_tight_1to1() -> PresetDataset {
    let noise = [
        0.0, 0.0024, -0.0020, 0.0027, -0.0019, 0.0022, -0.0025, 0.0018, -0.0021, 0.0016,
    ];
    PresetDataset {
        id: "mock-5".to_owned(),
        name: "Tight 1:1".to_owned(),
        subtitle: "Synthetic tight 1:1 ([P]_t = 50 µM, K_d = 18 µM, R_max = 0.90)".to_owned(),
        protein_conc_um: 50.0,
        unit: "µM".to_owned(),
        ligand_concs_um: STD_CONCS_10.to_vec(),
        delta_shifts: synth_quad_responses(&STD_CONCS_10, 50.0, 18.0, 0.90, &noise),
    }
}

fn mock_6_weak_1to1() -> PresetDataset {
    let noise = [
        0.0, -0.0017, 0.0023, -0.0022, 0.0026, -0.0018, 0.0021, -0.0024, 0.0019, -0.0015,
    ];
    PresetDataset {
        id: "mock-6".to_owned(),
        name: "Weak 1:1 Control".to_owned(),
        subtitle: "Synthetic weak 1:1 ([P]_t = 50 µM, K_d = 240 µM, R_max = 0.68)".to_owned(),
        protein_conc_um: 50.0,
        unit: "µM".to_owned(),
        ligand_concs_um: STD_CONCS_10.to_vec(),
        delta_shifts: synth_quad_responses(&STD_CONCS_10, 50.0, 240.0, 0.68, &noise),
    }
}

/// Returns all 6 individual 100% synthetic ("mock real") titration curves (`mock-1`..`mock-6`).
pub fn list_presets() -> Vec<PresetDataset> {
    vec![
        mock_1_true_potent_1to1(),
        mock_2_true_aggregator(),
        mock_3_low_pt_control(),
        mock_4_high_pt_control(),
        mock_5_tight_1to1(),
        mock_6_weak_1to1(),
    ]
}

pub fn get_preset(id: &str) -> Option<PresetDataset> {
    let needle = id.trim().to_ascii_lowercase();
    list_presets().into_iter().find(|p| p.id == needle)
}

/// Returns the 3 preloaded 2-curve synthetic comparison pairs.
pub fn list_comparison_presets() -> Vec<ComparisonPreset> {
    vec![
        ComparisonPreset {
            id: "depletion-vs-aggregation".to_owned(),
            name: "True Potent 1:1 vs. Aggregator".to_owned(),
            subtitle: "Both have naive Hill n ≈ 2.0 — only Curve #1 rescues to n = 1.0".to_owned(),
            curves: vec![mock_1_true_potent_1to1(), mock_2_true_aggregator()],
        },
        ComparisonPreset {
            id: "protein-conc-control".to_owned(),
            name: "Protein Conc. Control".to_owned(),
            subtitle: "Same 1:1 K_d = 35 µM at [P]_t = 20 µM vs. 100 µM".to_owned(),
            curves: vec![mock_3_low_pt_control(), mock_4_high_pt_control()],
        },
        ComparisonPreset {
            id: "tight-vs-weak-1to1".to_owned(),
            name: "Tight vs. Weak 1:1".to_owned(),
            subtitle: "K_d = 18 µM (strong depletion) vs. K_d = 240 µM".to_owned(),
            curves: vec![mock_5_tight_1to1(), mock_6_weak_1to1()],
        },
    ]
}

pub fn get_comparison_preset(id: &str) -> Option<ComparisonPreset> {
    let needle = id.trim().to_ascii_lowercase();
    list_comparison_presets()
        .into_iter()
        .find(|p| p.id == needle)
}
