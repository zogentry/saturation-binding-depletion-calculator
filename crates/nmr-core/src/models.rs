use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;

pub const SCHEMA_VERSION: &str = "1.0";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationError {
    pub message: String,
}

impl ValidationError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ValidationError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelName {
    SimpleHill,
    WilliamsonQuad,
    QuadHill,
}

impl ModelName {
    pub fn label(self) -> &'static str {
        match self {
            Self::SimpleHill => "Simple Hill",
            Self::WilliamsonQuad => "Williamson Quad (n=1)",
            Self::QuadHill => "Quad + Hill",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticSeverity {
    Clean,
    Mild,
    Caution,
    Risk,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FitConfig {
    pub kd_grid_size: usize,
    pub hill_n_grid: Vec<f64>,
    pub multi_start_count: usize,
    pub min_candidate_log_dist: f64,
    pub nelder_mead_max_iter: usize,
    pub nelder_mead_tol: f64,
    pub lm_max_iter: usize,
    pub lm_initial_lambda: f64,
    pub n_min: f64,
    pub n_max: f64,
    pub kd_min_factor: f64,
    pub kd_max_factor: f64,
    pub dmax_min_factor: f64,
    pub dmax_max_factor: f64,
    pub lfree_tol: f64,
    pub lfree_max_iter: usize,
    pub jacobian_rel_step: f64,
    pub aicc_variance_floor: f64,
    pub tier_clean_max: f64,
    pub tier_mild_max: f64,
    pub tier_caution_max: f64,
    pub curve_sample_points: usize,
}

impl Default for FitConfig {
    fn default() -> Self {
        Self {
            kd_grid_size: 44,
            hill_n_grid: vec![0.45, 0.70, 0.85, 1.0, 1.15, 1.35, 1.6, 2.0, 2.7, 3.8, 5.2],
            multi_start_count: 8,
            min_candidate_log_dist: 0.25,
            nelder_mead_max_iter: 700,
            nelder_mead_tol: 1e-11,
            lm_max_iter: 30,
            lm_initial_lambda: 1e-3,
            n_min: 0.2,
            n_max: 8.0,
            kd_min_factor: 1e-6,
            kd_max_factor: 1e4,
            dmax_min_factor: 0.05,
            dmax_max_factor: 500.0,
            lfree_tol: 1e-13,
            lfree_max_iter: 120,
            jacobian_rel_step: 1e-5,
            aicc_variance_floor: 1e-24,
            tier_clean_max: 1.15,
            tier_mild_max: 1.30,
            tier_caution_max: 1.50,
            curve_sample_points: 180,
        }
    }
}

impl FitConfig {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.kd_grid_size < 5 {
            return Err(ValidationError::new("kd_grid_size must be at least 5."));
        }
        if self.hill_n_grid.is_empty()
            || self.hill_n_grid.iter().any(|&n| !n.is_finite() || n <= 0.0)
        {
            return Err(ValidationError::new(
                "hill_n_grid must contain positive finite values.",
            ));
        }
        if self.multi_start_count < 1 {
            return Err(ValidationError::new(
                "multi_start_count must be at least 1.",
            ));
        }
        if !self.min_candidate_log_dist.is_finite() || self.min_candidate_log_dist < 0.0 {
            return Err(ValidationError::new(
                "min_candidate_log_dist must be finite and >= 0.",
            ));
        }
        if self.nelder_mead_max_iter < 10
            || !self.nelder_mead_tol.is_finite()
            || self.nelder_mead_tol <= 0.0
        {
            return Err(ValidationError::new(
                "Invalid Nelder-Mead iteration or tolerance settings.",
            ));
        }
        if self.lm_max_iter < 1
            || !self.lm_initial_lambda.is_finite()
            || self.lm_initial_lambda <= 0.0
        {
            return Err(ValidationError::new(
                "Invalid Levenberg-Marquardt settings.",
            ));
        }
        if !self.n_min.is_finite()
            || !self.n_max.is_finite()
            || self.n_min <= 0.0
            || self.n_min >= self.n_max
        {
            return Err(ValidationError::new(
                "n_min and n_max must be finite with 0 < n_min < n_max.",
            ));
        }
        if !self.kd_min_factor.is_finite()
            || !self.kd_max_factor.is_finite()
            || self.kd_min_factor <= 0.0
            || self.kd_min_factor >= self.kd_max_factor
        {
            return Err(ValidationError::new(
                "kd_min_factor and kd_max_factor must satisfy 0 < min < max.",
            ));
        }
        if !self.dmax_min_factor.is_finite()
            || !self.dmax_max_factor.is_finite()
            || self.dmax_min_factor <= 0.0
            || self.dmax_min_factor >= self.dmax_max_factor
        {
            return Err(ValidationError::new(
                "dmax_min_factor and dmax_max_factor must satisfy 0 < min < max.",
            ));
        }
        if !self.lfree_tol.is_finite() || self.lfree_tol <= 0.0 || self.lfree_max_iter < 10 {
            return Err(ValidationError::new(
                "Invalid [L]_free root-finder tolerance or iteration limit.",
            ));
        }
        if !self.jacobian_rel_step.is_finite()
            || self.jacobian_rel_step <= 0.0
            || self.jacobian_rel_step >= 0.1
        {
            return Err(ValidationError::new(
                "jacobian_rel_step must be in (0, 0.1).",
            ));
        }
        if !self.aicc_variance_floor.is_finite() || self.aicc_variance_floor <= 0.0 {
            return Err(ValidationError::new(
                "aicc_variance_floor must be positive and finite.",
            ));
        }
        if !self.tier_clean_max.is_finite()
            || !self.tier_mild_max.is_finite()
            || !self.tier_caution_max.is_finite()
            || !(self.tier_clean_max < self.tier_mild_max
                && self.tier_mild_max < self.tier_caution_max)
        {
            return Err(ValidationError::new(
                "Diagnostic tiers must satisfy tier_clean_max < tier_mild_max < tier_caution_max.",
            ));
        }
        if self.curve_sample_points < 20 {
            return Err(ValidationError::new(
                "curve_sample_points must be at least 20.",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Deserialize)]
struct RawTitrationInput {
    protein_conc_um: f64,
    ligand_concs_um: Vec<f64>,
    delta_shifts: Vec<f64>,
    #[serde(default = "default_unit")]
    unit: String,
}

fn default_unit() -> String {
    "µM".to_owned()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "RawTitrationInput")]
pub struct TitrationInput {
    protein_conc_um: f64,
    ligand_concs_um: Vec<f64>,
    delta_shifts: Vec<f64>,
    unit: String,
}

impl TryFrom<RawTitrationInput> for TitrationInput {
    type Error = ValidationError;

    fn try_from(raw: RawTitrationInput) -> Result<Self, Self::Error> {
        Self::try_new_with_unit(
            raw.protein_conc_um,
            raw.ligand_concs_um,
            raw.delta_shifts,
            raw.unit,
        )
    }
}

impl TitrationInput {
    pub fn try_new(
        protein_conc_um: f64,
        ligand_concs_um: Vec<f64>,
        delta_shifts: Vec<f64>,
    ) -> Result<Self, ValidationError> {
        Self::try_new_with_unit(protein_conc_um, ligand_concs_um, delta_shifts, "µM")
    }

    pub fn try_new_with_unit(
        protein_conc_um: f64,
        ligand_concs_um: Vec<f64>,
        delta_shifts: Vec<f64>,
        unit: impl Into<String>,
    ) -> Result<Self, ValidationError> {
        let unit = unit.into().trim().to_owned();
        if unit.is_empty() {
            return Err(ValidationError::new(
                "Concentration unit must not be empty.",
            ));
        }
        if !protein_conc_um.is_finite() || protein_conc_um <= 0.0 {
            return Err(ValidationError::new(
                "Total macromolecule concentration [P]_t must be a finite number > 0.",
            ));
        }
        if ligand_concs_um.len() != delta_shifts.len() {
            return Err(ValidationError::new(format!(
                "Length mismatch: {} ligand concentrations vs {} chemical shifts.",
                ligand_concs_um.len(),
                delta_shifts.len()
            )));
        }
        if ligand_concs_um.len() < 4 {
            return Err(ValidationError::new(
                "At least 4 titration points are required for nonlinear fitting.",
            ));
        }

        let mut distinct_pos = BTreeSet::new();
        for (idx, &conc) in ligand_concs_um.iter().enumerate() {
            if !conc.is_finite() || conc < 0.0 {
                return Err(ValidationError::new(format!(
                    "Invalid ligand concentration at index {idx}: must be finite and >= 0."
                )));
            }
            if conc > 0.0 {
                distinct_pos.insert(conc.to_bits());
            }
        }
        if distinct_pos.len() < 3 {
            return Err(ValidationError::new(
                "At least 3 distinct positive ligand concentrations are required.",
            ));
        }

        let mut min_shift = f64::INFINITY;
        let mut max_shift = f64::NEG_INFINITY;
        for (idx, &shift) in delta_shifts.iter().enumerate() {
            if !shift.is_finite() {
                return Err(ValidationError::new(format!(
                    "Invalid chemical shift at index {idx}: must be finite."
                )));
            }
            if shift < min_shift {
                min_shift = shift;
            }
            if shift > max_shift {
                max_shift = shift;
            }
        }
        if !(max_shift > 0.0 && (max_shift - min_shift) > 0.0) {
            return Err(ValidationError::new(
                "Chemical shifts must exhibit positive binding response variation.",
            ));
        }

        Ok(Self {
            protein_conc_um,
            ligand_concs_um,
            delta_shifts,
            unit,
        })
    }

    pub fn protein_conc_um(&self) -> f64 {
        self.protein_conc_um
    }

    pub fn ligand_concs_um(&self) -> &[f64] {
        &self.ligand_concs_um
    }

    pub fn delta_shifts(&self) -> &[f64] {
        &self.delta_shifts
    }

    pub fn unit(&self) -> &str {
        &self.unit
    }
}

#[derive(Debug, Clone, Deserialize)]
struct RawIndexedTitrationInput {
    index: usize,
    label: String,
    input: TitrationInput,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "RawIndexedTitrationInput")]
pub struct IndexedTitrationInput {
    pub index: usize,
    pub label: String,
    pub input: TitrationInput,
}

impl TryFrom<RawIndexedTitrationInput> for IndexedTitrationInput {
    type Error = ValidationError;

    fn try_from(raw: RawIndexedTitrationInput) -> Result<Self, Self::Error> {
        Self::try_new(raw.index, raw.label, raw.input)
    }
}

impl IndexedTitrationInput {
    pub fn try_new(
        index: usize,
        label: impl Into<String>,
        input: TitrationInput,
    ) -> Result<Self, ValidationError> {
        if index == 0 {
            return Err(ValidationError::new("Curve index must be 1-based (>= 1)."));
        }
        let label = label.into().trim().to_owned();
        if label.is_empty() {
            return Err(ValidationError::new("Curve label must not be empty."));
        }
        Ok(Self {
            index,
            label,
            input,
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
struct RawComparisonInput {
    curves: Vec<IndexedTitrationInput>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "RawComparisonInput")]
pub struct ComparisonInput {
    pub curves: Vec<IndexedTitrationInput>,
}

impl TryFrom<RawComparisonInput> for ComparisonInput {
    type Error = ValidationError;

    fn try_from(raw: RawComparisonInput) -> Result<Self, Self::Error> {
        Self::try_new(raw.curves)
    }
}

impl ComparisonInput {
    pub fn try_new(curves: Vec<IndexedTitrationInput>) -> Result<Self, ValidationError> {
        if curves.is_empty() || curves.len() > 2 {
            return Err(ValidationError::new(format!(
                "ComparisonInput requires 1 or 2 curves, got {}.",
                curves.len()
            )));
        }
        for (pos, curve) in curves.iter().enumerate() {
            let expected = pos + 1;
            if curve.index != expected {
                return Err(ValidationError::new(format!(
                    "ComparisonInput curve indices must be consecutive 1..={}, expected {} at position {} but got {}.",
                    curves.len(),
                    expected,
                    pos,
                    curve.index
                )));
            }
            if curve.label.trim().is_empty() {
                return Err(ValidationError::new(format!(
                    "Curve #{expected} label must not be empty."
                )));
            }
        }
        Ok(Self { curves })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParameterEstimate {
    pub value: f64,
    pub std_error: Option<f64>,
    pub ci95_low: Option<f64>,
    pub ci95_high: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PointDiagnostic {
    pub index: usize,
    pub ligand_total: f64,
    pub delta_obs: f64,
    pub delta_pred: f64,
    pub residual: f64,
    pub ligand_free: f64,
    pub bound_conc: f64,
    pub depletion_pct: f64,
    pub occupancy_theta: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelFitResult {
    pub model: ModelName,
    pub label: String,
    pub num_params: usize,
    pub dmax: ParameterEstimate,
    pub kd: ParameterEstimate,
    pub hill_n: ParameterEstimate,
    pub rmse: f64,
    pub residual_se: f64,
    pub r_squared: f64,
    pub rss: f64,
    pub aic: f64,
    pub aicc: Option<f64>,
    pub bic: f64,
    pub delta_aicc: Option<f64>,
    pub dof: usize,
    pub t_critical_95: f64,
    pub pt_over_kd: f64,
    pub jacobian_conditioned: bool,
    pub points: Vec<PointDiagnostic>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiagnosticSummary {
    pub severity: DiagnosticSeverity,
    pub tier: String,
    pub badge: String,
    pub headline: String,
    pub summary: String,
    pub n_corrected: f64,
    pub n_apparent: f64,
    pub pt_over_kd: f64,
    pub min_pos_conc: f64,
    pub protein_conc: f64,
    pub unit: String,
    pub delta_aicc_quad_vs_quad_hill: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FitReport {
    pub schema_version: String,
    pub unit: String,
    pub protein_conc: f64,
    pub n_points: usize,
    pub min_pos_conc: f64,
    pub max_conc: f64,
    pub has_zero_point: bool,
    pub is_sorted: bool,
    pub max_depletion_pct: f64,
    pub best_model: ModelName,
    pub simple_hill: ModelFitResult,
    pub williamson_quad: ModelFitResult,
    pub quad_hill: ModelFitResult,
    pub diagnostic: DiagnosticSummary,
}

impl FitReport {
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    pub fn from_json(payload: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(payload)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IndexedFitReport {
    pub index: usize,
    pub label: String,
    pub report: FitReport,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComparisonMetrics {
    pub kd_ratio_2_over_1: f64,
    pub delta_kd: f64,
    pub delta_hill_n: f64,
    pub delta_dmax: f64,
    pub same_unit: bool,
    pub unit_1: String,
    pub unit_2: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComparisonReport {
    pub schema_version: String,
    pub curves: Vec<IndexedFitReport>,
    pub comparison: Option<ComparisonMetrics>,
}

impl ComparisonReport {
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    pub fn from_json(payload: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(payload)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PresetDataset {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub protein_conc_um: f64,
    pub unit: String,
    pub ligand_concs_um: Vec<f64>,
    pub delta_shifts: Vec<f64>,
}

impl PresetDataset {
    pub fn to_titration_input(&self) -> Result<TitrationInput, ValidationError> {
        TitrationInput::try_new_with_unit(
            self.protein_conc_um,
            self.ligand_concs_um.clone(),
            self.delta_shifts.clone(),
            self.unit.clone(),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComparisonPreset {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub curves: Vec<PresetDataset>,
}

impl ComparisonPreset {
    pub fn to_comparison_input(&self) -> Result<ComparisonInput, ValidationError> {
        let mut indexed = Vec::with_capacity(self.curves.len());
        for (pos, curve) in self.curves.iter().enumerate() {
            indexed.push(IndexedTitrationInput::try_new(
                pos + 1,
                curve.name.clone(),
                curve.to_titration_input()?,
            )?);
        }
        ComparisonInput::try_new(indexed)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CurvePoint {
    pub ligand_total: f64,
    pub simple_hill: f64,
    pub williamson_quad: f64,
    pub quad_hill: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CurveSamples {
    pub linear: Vec<CurvePoint>,
    pub log_x: Vec<CurvePoint>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IndexedCurveSamples {
    pub index: usize,
    pub label: String,
    pub samples: CurveSamples,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComparisonCurveSamples {
    pub max_conc: f64,
    pub min_pos_conc: f64,
    pub has_zero_point: bool,
    pub curves: Vec<IndexedCurveSamples>,
}
