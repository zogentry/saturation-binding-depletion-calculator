from __future__ import annotations

import json
import math
import subprocess
from dataclasses import FrozenInstanceError
from pathlib import Path

import pytest

from nmr_csp_fitter import (
    SCHEMA_VERSION,
    ComparisonInput,
    ComparisonMetrics,
    ComparisonReport,
    DiagnosticSeverity,
    DiagnosticSummary,
    FitConfig,
    FitReport,
    IndexedFitReport,
    IndexedTitrationInput,
    ModelFitResult,
    ModelName,
    ParameterEstimate,
    PointDiagnostic,
    TitrationInput,
    fit_comparison,
    fit_titration,
    list_comparison_presets,
    list_presets,
    resolve_nmr_fit_binary,
)


def test_frozen_dataclasses_and_validation() -> None:
    cfg = FitConfig()
    assert isinstance(cfg.hill_n_grid, tuple)
    with pytest.raises(FrozenInstanceError):
        cfg.kd_grid_size = 10  # type: ignore[misc]

    titration = TitrationInput(
        protein_conc_um=50.0,
        ligand_concs_um=(0.0, 25.0, 50.0, 100.0, 250.0),
        delta_shifts=(0.0, 0.25, 0.45, 0.65, 0.78),
    )
    assert isinstance(titration.ligand_concs_um, tuple)
    with pytest.raises(FrozenInstanceError):
        titration.protein_conc_um = 99.0  # type: ignore[misc]

    c1 = IndexedTitrationInput(index=1, label="Curve A", input=titration)
    cmp_in = ComparisonInput(curves=(c1,))
    with pytest.raises(FrozenInstanceError):
        cmp_in.curves = ()  # type: ignore[misc]

    with pytest.raises(ValueError, match="protein_conc_um"):
        TitrationInput(0.0, (0.0, 10.0, 50.0, 100.0), (0.0, 0.2, 0.5, 0.7))
    with pytest.raises(ValueError, match="At least 4"):
        TitrationInput(50.0, (10.0, 50.0, 100.0), (0.2, 0.5, 0.7))
    with pytest.raises(ValueError, match="Length mismatch"):
        TitrationInput(50.0, (0.0, 10.0, 50.0, 100.0), (0.0, 0.2, 0.5))
    with pytest.raises(ValueError, match="3 distinct positive"):
        TitrationInput(50.0, (0.0, 25.0, 25.0, 100.0), (0.0, 0.2, 0.21, 0.7))
    with pytest.raises(ValueError, match="finite"):
        TitrationInput(50.0, (0.0, 10.0, math.nan, 100.0), (0.0, 0.2, 0.5, 0.7))
    with pytest.raises(ValueError, match="1-based"):
        IndexedTitrationInput(index=0, label="Bad", input=titration)
    with pytest.raises(ValueError, match="consecutive"):
        ComparisonInput(curves=(IndexedTitrationInput(index=2, label="Bad", input=titration),))
    with pytest.raises(ValueError, match="1 or 2"):
        ComparisonInput(curves=())
    with pytest.raises(ValueError, match="std_error"):
        ParameterEstimate(value=10.0, std_error=-0.5)
    with pytest.raises(ValueError, match="depletion_pct"):
        PointDiagnostic(0, 50.0, 0.4, 0.4, 0.0, 20.0, 30.0, 120.0, 0.5)


def test_presets_and_comparison_bridge_parity(tmp_path: Path) -> None:
    binary = resolve_nmr_fit_binary()
    presets = list_presets(bin_path=binary)
    assert len(presets) == 6
    assert [p.id for p in presets] == [f"mock-{i}" for i in range(1, 7)]

    for preset in presets:
        report = fit_titration(preset.to_titration_input(), FitConfig(), bin_path=binary)
        assert report.schema_version == SCHEMA_VERSION
        assert isinstance(report.quad_hill, ModelFitResult)
        assert isinstance(report.diagnostic, DiagnosticSummary)
        assert report.quad_hill.r_squared > 0.999
        assert FitReport.from_json(report.to_json()) == report

    pairs = list_comparison_presets(bin_path=binary)
    assert [p.id for p in pairs] == [
        "depletion-vs-aggregation",
        "protein-conc-control",
        "tight-vs-weak-1to1",
    ]

    for pair in pairs:
        cmp_input = pair.to_comparison_input()
        cmp_report = fit_comparison(cmp_input, FitConfig(), bin_path=binary)
        assert isinstance(cmp_report, ComparisonReport)
        assert len(cmp_report.curves) == 2
        assert isinstance(cmp_report.curves[0], IndexedFitReport)
        assert isinstance(cmp_report.comparison, ComparisonMetrics)
        assert cmp_report.comparison.same_unit is True
        assert ComparisonReport.from_json(cmp_report.to_json()) == cmp_report

        with pytest.raises(FrozenInstanceError):
            cmp_report.schema_version = "2.0"  # type: ignore[misc]

        cli_proc = subprocess.run(
            [binary, "--compare-preset", pair.id, "--format", "json"],
            text=True,
            capture_output=True,
            check=True,
            timeout=30,
        )
        assert ComparisonReport.from_json(cli_proc.stdout) == cmp_report

    # Verify depletion-vs-aggregation hit-triage diagnostics
    dep_vs_agg = fit_comparison(pairs[0].to_comparison_input(), bin_path=binary)
    assert dep_vs_agg.curves[0].report.diagnostic.severity == DiagnosticSeverity.CLEAN
    assert dep_vs_agg.curves[0].report.diagnostic.badge == "True 1:1 Hit — Rescued (n <= 1.15)"
    assert dep_vs_agg.curves[1].report.diagnostic.severity == DiagnosticSeverity.RISK
    assert (
        dep_vs_agg.curves[1].report.diagnostic.badge
        == "Likely False Positive / Aggregator (n > 1.50)"
    )
    assert dep_vs_agg.curves[0].report.simple_hill.hill_n.value >= 1.75
    assert 0.95 <= dep_vs_agg.curves[0].report.quad_hill.hill_n.value <= 1.08
    assert dep_vs_agg.curves[1].report.simple_hill.hill_n.value >= 1.9
    assert dep_vs_agg.curves[1].report.quad_hill.hill_n.value >= 1.85

    # Test CLI --compare-input, --normalized SVG, and markdown/table output
    cmp_json_path = tmp_path / "compare.json"
    cmp_json_path.write_text(pairs[0].to_comparison_input().to_json(), encoding="utf-8")
    svg_path = tmp_path / "compare-norm.svg"
    md_proc = subprocess.run(
        [
            binary,
            "--compare-input",
            str(cmp_json_path),
            "--format",
            "markdown",
            "--svg",
            str(svg_path),
            "--log-x",
            "--normalized",
        ],
        text=True,
        capture_output=True,
        check=True,
        timeout=30,
    )
    assert "Saturation-Binding Multi-Curve Comparison Summary" in md_proc.stdout
    svg_text = svg_path.read_text(encoding="utf-8")
    assert svg_text.startswith("<svg ")
    assert "Normalized Response R / R_max" in svg_text
    assert "NaN" not in svg_text


def test_single_curve_comparison_and_schema_guard() -> None:
    titration = TitrationInput(
        protein_conc_um=50_000.0,
        ligand_concs_um=(250_000.0, 25_000.0, 1_000_000.0, 100_000.0, 500_000.0, 2_000_000.0),
        delta_shifts=(0.74, 0.25, 0.80, 0.62, 0.78, 0.81),
        unit="nM",
    )
    cmp_in = ComparisonInput(
        curves=(IndexedTitrationInput(index=1, label="Single nM", input=titration),)
    )
    report = fit_comparison(cmp_in)
    assert len(report.curves) == 1
    assert report.comparison is None
    assert report.curves[0].report.unit == "nM"
    assert report.curves[0].report.best_model in tuple(ModelName)

    bad_payload = json.loads(report.to_json())
    bad_payload["schema_version"] = "9.9"
    with pytest.raises(ValueError, match="schema_version"):
        ComparisonReport.from_dict(bad_payload)
