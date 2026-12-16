#![forbid(unsafe_code)]
#![deny(clippy::all)]

use nmr_core::{
    fit_all_models, fit_comparison, list_comparison_presets, list_presets,
    sample_comparison_curves, sample_curves, ComparisonInput, ComparisonReport, FitConfig,
    FitReport, TitrationInput,
};
use serde_json::Value;
use wasm_bindgen::prelude::*;

fn parse_fit_request(input_json: &str) -> Result<(TitrationInput, FitConfig), String> {
    let val: Value =
        serde_json::from_str(input_json).map_err(|err| format!("Invalid JSON input: {err}"))?;
    let obj = val
        .as_object()
        .ok_or_else(|| "Input payload must be a JSON object.".to_owned())?;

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

fn parse_comparison_request(input_json: &str) -> Result<(ComparisonInput, FitConfig), String> {
    let val: Value =
        serde_json::from_str(input_json).map_err(|err| format!("Invalid JSON input: {err}"))?;
    let obj = val
        .as_object()
        .ok_or_else(|| "Comparison payload must be a JSON object.".to_owned())?;

    let config: FitConfig = match obj.get("config") {
        Some(cfg_val) => serde_json::from_value(cfg_val.clone()).map_err(|err| err.to_string())?,
        None => FitConfig::default(),
    };

    if let Some(cmp_val) = obj.get("comparison") {
        let comparison: ComparisonInput =
            serde_json::from_value(cmp_val.clone()).map_err(|err| err.to_string())?;
        return Ok((comparison, config));
    }

    let comparison: ComparisonInput = serde_json::from_value(val).map_err(|err| err.to_string())?;
    Ok((comparison, config))
}

#[wasm_bindgen]
pub fn list_presets_json() -> Result<String, JsValue> {
    let presets = list_presets();
    serde_json::to_string(&presets)
        .map_err(|err| JsValue::from_str(&format!("Failed to serialize presets: {err}")))
}

#[wasm_bindgen]
pub fn list_comparison_presets_json() -> Result<String, JsValue> {
    let presets = list_comparison_presets();
    serde_json::to_string(&presets)
        .map_err(|err| JsValue::from_str(&format!("Failed to serialize comparison presets: {err}")))
}

#[wasm_bindgen]
pub fn fit_titration_json(input_json: &str) -> Result<String, JsValue> {
    let (titration, config) =
        parse_fit_request(input_json).map_err(|msg| JsValue::from_str(&msg))?;
    let report =
        fit_all_models(&titration, &config).map_err(|err| JsValue::from_str(&err.to_string()))?;
    serde_json::to_string(&report)
        .map_err(|err| JsValue::from_str(&format!("Failed to serialize fit report: {err}")))
}

#[wasm_bindgen]
pub fn sample_curves_json(report_json: &str) -> Result<String, JsValue> {
    let report: FitReport = serde_json::from_str(report_json)
        .map_err(|err| JsValue::from_str(&format!("Invalid fit report JSON: {err}")))?;
    let curves = sample_curves(&report, &FitConfig::default())
        .map_err(|err| JsValue::from_str(&err.to_string()))?;
    serde_json::to_string(&curves)
        .map_err(|err| JsValue::from_str(&format!("Failed to serialize curves: {err}")))
}

#[wasm_bindgen]
pub fn fit_comparison_json(input_json: &str) -> Result<String, JsValue> {
    let (comparison, config) =
        parse_comparison_request(input_json).map_err(|msg| JsValue::from_str(&msg))?;
    let report =
        fit_comparison(&comparison, &config).map_err(|err| JsValue::from_str(&err.to_string()))?;
    serde_json::to_string(&report)
        .map_err(|err| JsValue::from_str(&format!("Failed to serialize comparison report: {err}")))
}

#[wasm_bindgen]
pub fn sample_comparison_curves_json(report_json: &str) -> Result<String, JsValue> {
    let report: ComparisonReport = serde_json::from_str(report_json)
        .map_err(|err| JsValue::from_str(&format!("Invalid comparison report JSON: {err}")))?;
    let curves = sample_comparison_curves(&report, &FitConfig::default())
        .map_err(|err| JsValue::from_str(&err.to_string()))?;
    serde_json::to_string(&curves)
        .map_err(|err| JsValue::from_str(&format!("Failed to serialize comparison curves: {err}")))
}
