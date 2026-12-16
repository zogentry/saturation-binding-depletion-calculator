from __future__ import annotations

import json
import math
import os
import shutil
import subprocess
from dataclasses import asdict, dataclass
from enum import Enum
from pathlib import Path
from typing import Any

SCHEMA_VERSION = "1.0"


class ModelName(str, Enum):
    SIMPLE_HILL = "simple_hill"
    WILLIAMSON_QUAD = "williamson_quad"
    QUAD_HILL = "quad_hill"


class DiagnosticSeverity(str, Enum):
    CLEAN = "clean"
    MILD = "mild"
    CAUTION = "caution"
    RISK = "risk"


def _require_finite(value: Any, name: str) -> float:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise ValueError(f"{name} must be a real number, got {type(value).__name__}.")
    fval = float(value)
    if not math.isfinite(fval):
        raise ValueError(f"{name} must be finite, got {value!r}.")
    return fval


def _optional_finite(value: Any, name: str) -> float | None:
    if value is None:
        return None
    return _require_finite(value, name)


def _require_int(value: Any, name: str) -> int:
    if isinstance(value, bool) or not isinstance(value, int):
        raise ValueError(f"{name} must be an integer, got {type(value).__name__}.")
    return value


@dataclass(frozen=True)
class FitConfig:
    kd_grid_size: int = 44
    hill_n_grid: tuple[float, ...] = (0.45, 0.70, 0.85, 1.0, 1.15, 1.35, 1.6, 2.0, 2.7, 3.8, 5.2)
    multi_start_count: int = 8
    min_candidate_log_dist: float = 0.25
    nelder_mead_max_iter: int = 700
    nelder_mead_tol: float = 1e-11
    lm_max_iter: int = 30
    lm_initial_lambda: float = 1e-3
    n_min: float = 0.2
    n_max: float = 8.0
    kd_min_factor: float = 1e-6
    kd_max_factor: float = 1e4
    dmax_min_factor: float = 0.05
    dmax_max_factor: float = 500.0
    lfree_tol: float = 1e-13
    lfree_max_iter: int = 120
    jacobian_rel_step: float = 1e-5
    aicc_variance_floor: float = 1e-24
    tier_clean_max: float = 1.15
    tier_mild_max: float = 1.30
    tier_caution_max: float = 1.50
    curve_sample_points: int = 180

    def __post_init__(self) -> None:
        object.__setattr__(self, "kd_grid_size", _require_int(self.kd_grid_size, "kd_grid_size"))
        if self.kd_grid_size < 5:
            raise ValueError("kd_grid_size must be at least 5.")

        if isinstance(self.hill_n_grid, (str, bytes)):
            raise ValueError("hill_n_grid must be a sequence of positive floats.")
        n_grid = tuple(_require_finite(v, "hill_n_grid item") for v in self.hill_n_grid)
        if not n_grid or any(v <= 0.0 for v in n_grid):
            raise ValueError("hill_n_grid must contain positive finite numbers.")
        object.__setattr__(self, "hill_n_grid", n_grid)

        object.__setattr__(
            self, "multi_start_count", _require_int(self.multi_start_count, "multi_start_count")
        )
        if self.multi_start_count < 1:
            raise ValueError("multi_start_count must be at least 1.")

        min_dist = _require_finite(self.min_candidate_log_dist, "min_candidate_log_dist")
        if min_dist < 0.0:
            raise ValueError("min_candidate_log_dist must be >= 0.")
        object.__setattr__(self, "min_candidate_log_dist", min_dist)

        object.__setattr__(
            self,
            "nelder_mead_max_iter",
            _require_int(self.nelder_mead_max_iter, "nelder_mead_max_iter"),
        )
        if self.nelder_mead_max_iter < 10:
            raise ValueError("nelder_mead_max_iter must be >= 10.")

        nm_tol = _require_finite(self.nelder_mead_tol, "nelder_mead_tol")
        if nm_tol <= 0.0:
            raise ValueError("nelder_mead_tol must be > 0.")
        object.__setattr__(self, "nelder_mead_tol", nm_tol)

        object.__setattr__(self, "lm_max_iter", _require_int(self.lm_max_iter, "lm_max_iter"))
        if self.lm_max_iter < 1:
            raise ValueError("lm_max_iter must be >= 1.")

        lm_lam = _require_finite(self.lm_initial_lambda, "lm_initial_lambda")
        if lm_lam <= 0.0:
            raise ValueError("lm_initial_lambda must be > 0.")
        object.__setattr__(self, "lm_initial_lambda", lm_lam)

        n_min = _require_finite(self.n_min, "n_min")
        n_max = _require_finite(self.n_max, "n_max")
        if n_min <= 0.0 or n_min >= n_max:
            raise ValueError("n_min and n_max must satisfy 0 < n_min < n_max.")
        object.__setattr__(self, "n_min", n_min)
        object.__setattr__(self, "n_max", n_max)

        kd_min = _require_finite(self.kd_min_factor, "kd_min_factor")
        kd_max = _require_finite(self.kd_max_factor, "kd_max_factor")
        if kd_min <= 0.0 or kd_min >= kd_max:
            raise ValueError("kd_min_factor and kd_max_factor must satisfy 0 < min < max.")
        object.__setattr__(self, "kd_min_factor", kd_min)
        object.__setattr__(self, "kd_max_factor", kd_max)

        d_min = _require_finite(self.dmax_min_factor, "dmax_min_factor")
        d_max = _require_finite(self.dmax_max_factor, "dmax_max_factor")
        if d_min <= 0.0 or d_min >= d_max:
            raise ValueError("dmax_min_factor and dmax_max_factor must satisfy 0 < min < max.")
        object.__setattr__(self, "dmax_min_factor", d_min)
        object.__setattr__(self, "dmax_max_factor", d_max)

        lf_tol = _require_finite(self.lfree_tol, "lfree_tol")
        if lf_tol <= 0.0:
            raise ValueError("lfree_tol must be > 0.")
        object.__setattr__(self, "lfree_tol", lf_tol)

        object.__setattr__(
            self, "lfree_max_iter", _require_int(self.lfree_max_iter, "lfree_max_iter")
        )
        if self.lfree_max_iter < 10:
            raise ValueError("lfree_max_iter must be >= 10.")

        jac_step = _require_finite(self.jacobian_rel_step, "jacobian_rel_step")
        if jac_step <= 0.0 or jac_step >= 0.1:
            raise ValueError("jacobian_rel_step must be in (0, 0.1).")
        object.__setattr__(self, "jacobian_rel_step", jac_step)

        floor = _require_finite(self.aicc_variance_floor, "aicc_variance_floor")
        if floor <= 0.0:
            raise ValueError("aicc_variance_floor must be > 0.")
        object.__setattr__(self, "aicc_variance_floor", floor)

        t_clean = _require_finite(self.tier_clean_max, "tier_clean_max")
        t_mild = _require_finite(self.tier_mild_max, "tier_mild_max")
        t_caution = _require_finite(self.tier_caution_max, "tier_caution_max")
        if not (t_clean < t_mild < t_caution):
            raise ValueError(
                "Diagnostic thresholds must satisfy tier_clean_max < tier_mild_max < tier_caution_max."
            )
        object.__setattr__(self, "tier_clean_max", t_clean)
        object.__setattr__(self, "tier_mild_max", t_mild)
        object.__setattr__(self, "tier_caution_max", t_caution)

        object.__setattr__(
            self,
            "curve_sample_points",
            _require_int(self.curve_sample_points, "curve_sample_points"),
        )
        if self.curve_sample_points < 20:
            raise ValueError("curve_sample_points must be >= 20.")

    def to_dict(self) -> dict[str, Any]:
        raw = asdict(self)
        raw["hill_n_grid"] = list(self.hill_n_grid)
        return raw

    def to_json(self) -> str:
        return json.dumps(self.to_dict())

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> FitConfig:
        if not isinstance(data, dict):
            raise ValueError("FitConfig JSON must decode to an object.")
        kwargs = dict(data)
        if "hill_n_grid" in kwargs:
            kwargs["hill_n_grid"] = tuple(kwargs["hill_n_grid"])
        return cls(**kwargs)

    @classmethod
    def from_json(cls, payload: str) -> FitConfig:
        return cls.from_dict(json.loads(payload))


@dataclass(frozen=True)
class TitrationInput:
    protein_conc_um: float
    ligand_concs_um: tuple[float, ...]
    delta_shifts: tuple[float, ...]
    unit: str = "µM"

    def __post_init__(self) -> None:
        pt = _require_finite(self.protein_conc_um, "protein_conc_um")
        if pt <= 0.0:
            raise ValueError("protein_conc_um must be > 0.")
        object.__setattr__(self, "protein_conc_um", pt)

        if isinstance(self.ligand_concs_um, (str, bytes)) or isinstance(
            self.delta_shifts, (str, bytes)
        ):
            raise ValueError("ligand_concs_um and delta_shifts must be numeric sequences.")

        concs = tuple(_require_finite(v, "ligand_concs_um item") for v in self.ligand_concs_um)
        shifts = tuple(_require_finite(v, "delta_shifts item") for v in self.delta_shifts)

        if len(concs) != len(shifts):
            raise ValueError(
                f"Length mismatch: {len(concs)} concentrations vs {len(shifts)} shifts."
            )
        if len(concs) < 4:
            raise ValueError("At least 4 titration points are required.")
        if any(c < 0.0 for c in concs):
            raise ValueError("Ligand concentrations must be >= 0.")

        distinct_pos = {c for c in concs if c > 0.0}
        if len(distinct_pos) < 3:
            raise ValueError("At least 3 distinct positive ligand concentrations are required.")

        max_shift = max(shifts)
        min_shift = min(shifts)
        if not (max_shift > 0.0 and (max_shift - min_shift) > 0.0):
            raise ValueError("delta_shifts must show positive binding response variation.")

        if not isinstance(self.unit, str) or not self.unit.strip():
            raise ValueError("unit must be a non-empty string.")
        object.__setattr__(self, "unit", self.unit.strip())
        object.__setattr__(self, "ligand_concs_um", concs)
        object.__setattr__(self, "delta_shifts", shifts)

    def to_dict(self) -> dict[str, Any]:
        return {
            "protein_conc_um": self.protein_conc_um,
            "ligand_concs_um": list(self.ligand_concs_um),
            "delta_shifts": list(self.delta_shifts),
            "unit": self.unit,
        }

    def to_json(self) -> str:
        return json.dumps(self.to_dict())

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> TitrationInput:
        if not isinstance(data, dict):
            raise ValueError("TitrationInput JSON must decode to an object.")
        return cls(
            protein_conc_um=data["protein_conc_um"],
            ligand_concs_um=tuple(data["ligand_concs_um"]),
            delta_shifts=tuple(data["delta_shifts"]),
            unit=data.get("unit", "µM"),
        )

    @classmethod
    def from_json(cls, payload: str) -> TitrationInput:
        return cls.from_dict(json.loads(payload))


@dataclass(frozen=True)
class IndexedTitrationInput:
    index: int
    label: str
    input: TitrationInput

    def __post_init__(self) -> None:
        idx = _require_int(self.index, "index")
        if idx < 1:
            raise ValueError("Curve index must be 1-based (>= 1).")
        object.__setattr__(self, "index", idx)
        if not isinstance(self.label, str) or not self.label.strip():
            raise ValueError("Curve label must be a non-empty string.")
        object.__setattr__(self, "label", self.label.strip())
        if not isinstance(self.input, TitrationInput):
            raise ValueError("input must be a TitrationInput instance.")

    def to_dict(self) -> dict[str, Any]:
        return {
            "index": self.index,
            "label": self.label,
            "input": self.input.to_dict(),
        }

    def to_json(self) -> str:
        return json.dumps(self.to_dict())

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> IndexedTitrationInput:
        if not isinstance(data, dict):
            raise ValueError("IndexedTitrationInput must decode from a dict.")
        return cls(
            index=data["index"],
            label=data["label"],
            input=TitrationInput.from_dict(data["input"]),
        )

    @classmethod
    def from_json(cls, payload: str) -> IndexedTitrationInput:
        return cls.from_dict(json.loads(payload))


@dataclass(frozen=True)
class ComparisonInput:
    curves: tuple[IndexedTitrationInput, ...]

    def __post_init__(self) -> None:
        if isinstance(self.curves, (str, bytes)):
            raise ValueError("curves must be a sequence of IndexedTitrationInput.")
        items = tuple(self.curves)
        if not (1 <= len(items) <= 2):
            raise ValueError(f"ComparisonInput requires 1 or 2 curves, got {len(items)}.")
        for pos, curve in enumerate(items):
            if not isinstance(curve, IndexedTitrationInput):
                raise ValueError("All curves must be IndexedTitrationInput instances.")
            expected = pos + 1
            if curve.index != expected:
                raise ValueError(
                    f"Curve indices must be consecutive 1..={len(items)}; expected {expected}, got {curve.index}."
                )
        object.__setattr__(self, "curves", items)

    def to_dict(self) -> dict[str, Any]:
        return {"curves": [c.to_dict() for c in self.curves]}

    def to_json(self) -> str:
        return json.dumps(self.to_dict())

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> ComparisonInput:
        if not isinstance(data, dict):
            raise ValueError("ComparisonInput must decode from a dict.")
        return cls(curves=tuple(IndexedTitrationInput.from_dict(c) for c in data["curves"]))

    @classmethod
    def from_json(cls, payload: str) -> ComparisonInput:
        return cls.from_dict(json.loads(payload))


@dataclass(frozen=True)
class ParameterEstimate:
    value: float
    std_error: float | None = None
    ci95_low: float | None = None
    ci95_high: float | None = None

    def __post_init__(self) -> None:
        object.__setattr__(self, "value", _require_finite(self.value, "value"))
        se = _optional_finite(self.std_error, "std_error")
        if se is not None and se < 0.0:
            raise ValueError("std_error must be >= 0.")
        low = _optional_finite(self.ci95_low, "ci95_low")
        high = _optional_finite(self.ci95_high, "ci95_high")
        if low is not None and high is not None and low > high:
            raise ValueError("ci95_low must be <= ci95_high.")
        object.__setattr__(self, "std_error", se)
        object.__setattr__(self, "ci95_low", low)
        object.__setattr__(self, "ci95_high", high)

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)

    def to_json(self) -> str:
        return json.dumps(self.to_dict())

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> ParameterEstimate:
        if not isinstance(data, dict):
            raise ValueError("ParameterEstimate must decode from a dict.")
        return cls(
            value=data["value"],
            std_error=data.get("std_error"),
            ci95_low=data.get("ci95_low"),
            ci95_high=data.get("ci95_high"),
        )

    @classmethod
    def from_json(cls, payload: str) -> ParameterEstimate:
        return cls.from_dict(json.loads(payload))


@dataclass(frozen=True)
class PointDiagnostic:
    index: int
    ligand_total: float
    delta_obs: float
    delta_pred: float
    residual: float
    ligand_free: float
    bound_conc: float
    depletion_pct: float
    occupancy_theta: float

    def __post_init__(self) -> None:
        idx = _require_int(self.index, "index")
        if idx < 0:
            raise ValueError("index must be >= 0.")
        object.__setattr__(self, "index", idx)
        lt = _require_finite(self.ligand_total, "ligand_total")
        if lt < 0.0:
            raise ValueError("ligand_total must be >= 0.")
        object.__setattr__(self, "ligand_total", lt)
        object.__setattr__(self, "delta_obs", _require_finite(self.delta_obs, "delta_obs"))
        object.__setattr__(self, "delta_pred", _require_finite(self.delta_pred, "delta_pred"))
        object.__setattr__(self, "residual", _require_finite(self.residual, "residual"))
        lf = _require_finite(self.ligand_free, "ligand_free")
        if lf < 0.0:
            raise ValueError("ligand_free must be >= 0.")
        object.__setattr__(self, "ligand_free", lf)
        bc = _require_finite(self.bound_conc, "bound_conc")
        if bc < 0.0:
            raise ValueError("bound_conc must be >= 0.")
        object.__setattr__(self, "bound_conc", bc)
        dep = _require_finite(self.depletion_pct, "depletion_pct")
        if dep < 0.0 or dep > 100.0:
            raise ValueError("depletion_pct must be in [0, 100].")
        object.__setattr__(self, "depletion_pct", dep)
        theta = _require_finite(self.occupancy_theta, "occupancy_theta")
        if theta < 0.0 or theta > 1.0:
            raise ValueError("occupancy_theta must be in [0, 1].")
        object.__setattr__(self, "occupancy_theta", theta)

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)

    def to_json(self) -> str:
        return json.dumps(self.to_dict())

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> PointDiagnostic:
        if not isinstance(data, dict):
            raise ValueError("PointDiagnostic must decode from a dict.")
        return cls(**data)

    @classmethod
    def from_json(cls, payload: str) -> PointDiagnostic:
        return cls.from_dict(json.loads(payload))


@dataclass(frozen=True)
class ModelFitResult:
    model: ModelName
    label: str
    num_params: int
    dmax: ParameterEstimate
    kd: ParameterEstimate
    hill_n: ParameterEstimate
    rmse: float
    residual_se: float
    r_squared: float
    rss: float
    aic: float
    aicc: float | None
    bic: float
    delta_aicc: float | None
    dof: int
    t_critical_95: float
    pt_over_kd: float
    jacobian_conditioned: bool
    points: tuple[PointDiagnostic, ...]

    def __post_init__(self) -> None:
        if not isinstance(self.model, ModelName):
            object.__setattr__(self, "model", ModelName(self.model))
        if not isinstance(self.label, str) or not self.label.strip():
            raise ValueError("label must be a non-empty string.")
        num_params = _require_int(self.num_params, "num_params")
        if num_params < 1:
            raise ValueError("num_params must be >= 1.")
        object.__setattr__(self, "num_params", num_params)
        if not isinstance(self.dmax, ParameterEstimate):
            raise ValueError("dmax must be a ParameterEstimate.")
        if not isinstance(self.kd, ParameterEstimate):
            raise ValueError("kd must be a ParameterEstimate.")
        if not isinstance(self.hill_n, ParameterEstimate):
            raise ValueError("hill_n must be a ParameterEstimate.")

        rmse = _require_finite(self.rmse, "rmse")
        if rmse < 0.0:
            raise ValueError("rmse must be >= 0.")
        object.__setattr__(self, "rmse", rmse)
        rse = _require_finite(self.residual_se, "residual_se")
        if rse < 0.0:
            raise ValueError("residual_se must be >= 0.")
        object.__setattr__(self, "residual_se", rse)
        object.__setattr__(self, "r_squared", _require_finite(self.r_squared, "r_squared"))
        rss = _require_finite(self.rss, "rss")
        if rss < 0.0:
            raise ValueError("rss must be >= 0.")
        object.__setattr__(self, "rss", rss)
        object.__setattr__(self, "aic", _require_finite(self.aic, "aic"))
        object.__setattr__(self, "aicc", _optional_finite(self.aicc, "aicc"))
        object.__setattr__(self, "bic", _require_finite(self.bic, "bic"))
        object.__setattr__(self, "delta_aicc", _optional_finite(self.delta_aicc, "delta_aicc"))

        dof = _require_int(self.dof, "dof")
        if dof < 1:
            raise ValueError("dof must be >= 1.")
        object.__setattr__(self, "dof", dof)
        object.__setattr__(
            self, "t_critical_95", _require_finite(self.t_critical_95, "t_critical_95")
        )
        pt_kd = _require_finite(self.pt_over_kd, "pt_over_kd")
        if pt_kd < 0.0:
            raise ValueError("pt_over_kd must be >= 0.")
        object.__setattr__(self, "pt_over_kd", pt_kd)

        if not isinstance(self.jacobian_conditioned, bool):
            raise ValueError("jacobian_conditioned must be a bool.")

        pts = tuple(self.points)
        if not pts or not all(isinstance(p, PointDiagnostic) for p in pts):
            raise ValueError("points must be a non-empty tuple of PointDiagnostic.")
        object.__setattr__(self, "points", pts)

    def to_dict(self) -> dict[str, Any]:
        return {
            "model": self.model.value,
            "label": self.label,
            "num_params": self.num_params,
            "dmax": self.dmax.to_dict(),
            "kd": self.kd.to_dict(),
            "hill_n": self.hill_n.to_dict(),
            "rmse": self.rmse,
            "residual_se": self.residual_se,
            "r_squared": self.r_squared,
            "rss": self.rss,
            "aic": self.aic,
            "aicc": self.aicc,
            "bic": self.bic,
            "delta_aicc": self.delta_aicc,
            "dof": self.dof,
            "t_critical_95": self.t_critical_95,
            "pt_over_kd": self.pt_over_kd,
            "jacobian_conditioned": self.jacobian_conditioned,
            "points": [p.to_dict() for p in self.points],
        }

    def to_json(self) -> str:
        return json.dumps(self.to_dict())

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> ModelFitResult:
        if not isinstance(data, dict):
            raise ValueError("ModelFitResult must decode from a dict.")
        return cls(
            model=ModelName(data["model"]),
            label=data["label"],
            num_params=data["num_params"],
            dmax=ParameterEstimate.from_dict(data["dmax"]),
            kd=ParameterEstimate.from_dict(data["kd"]),
            hill_n=ParameterEstimate.from_dict(data["hill_n"]),
            rmse=data["rmse"],
            residual_se=data["residual_se"],
            r_squared=data["r_squared"],
            rss=data["rss"],
            aic=data["aic"],
            aicc=data.get("aicc"),
            bic=data["bic"],
            delta_aicc=data.get("delta_aicc"),
            dof=data["dof"],
            t_critical_95=data["t_critical_95"],
            pt_over_kd=data["pt_over_kd"],
            jacobian_conditioned=data["jacobian_conditioned"],
            points=tuple(PointDiagnostic.from_dict(p) for p in data["points"]),
        )

    @classmethod
    def from_json(cls, payload: str) -> ModelFitResult:
        return cls.from_dict(json.loads(payload))


@dataclass(frozen=True)
class DiagnosticSummary:
    severity: DiagnosticSeverity
    tier: str
    badge: str
    headline: str
    summary: str
    n_corrected: float
    n_apparent: float
    pt_over_kd: float
    min_pos_conc: float
    protein_conc: float
    unit: str
    delta_aicc_quad_vs_quad_hill: float | None = None

    def __post_init__(self) -> None:
        if not isinstance(self.severity, DiagnosticSeverity):
            object.__setattr__(self, "severity", DiagnosticSeverity(self.severity))
        for field_name in ("tier", "badge", "headline", "summary", "unit"):
            val = getattr(self, field_name)
            if not isinstance(val, str) or not val.strip():
                raise ValueError(f"{field_name} must be a non-empty string.")
        object.__setattr__(self, "n_corrected", _require_finite(self.n_corrected, "n_corrected"))
        object.__setattr__(self, "n_apparent", _require_finite(self.n_apparent, "n_apparent"))
        object.__setattr__(self, "pt_over_kd", _require_finite(self.pt_over_kd, "pt_over_kd"))
        min_pos = _require_finite(self.min_pos_conc, "min_pos_conc")
        if min_pos <= 0.0:
            raise ValueError("min_pos_conc must be > 0.")
        object.__setattr__(self, "min_pos_conc", min_pos)
        pt = _require_finite(self.protein_conc, "protein_conc")
        if pt <= 0.0:
            raise ValueError("protein_conc must be > 0.")
        object.__setattr__(self, "protein_conc", pt)
        object.__setattr__(
            self,
            "delta_aicc_quad_vs_quad_hill",
            _optional_finite(
                self.delta_aicc_quad_vs_quad_hill, "delta_aicc_quad_vs_quad_hill"
            ),
        )

    def to_dict(self) -> dict[str, Any]:
        d = asdict(self)
        d["severity"] = self.severity.value
        return d

    def to_json(self) -> str:
        return json.dumps(self.to_dict())

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> DiagnosticSummary:
        if not isinstance(data, dict):
            raise ValueError("DiagnosticSummary must decode from a dict.")
        return cls(
            severity=DiagnosticSeverity(data["severity"]),
            tier=data["tier"],
            badge=data["badge"],
            headline=data["headline"],
            summary=data["summary"],
            n_corrected=data["n_corrected"],
            n_apparent=data["n_apparent"],
            pt_over_kd=data["pt_over_kd"],
            min_pos_conc=data["min_pos_conc"],
            protein_conc=data["protein_conc"],
            unit=data["unit"],
            delta_aicc_quad_vs_quad_hill=data.get("delta_aicc_quad_vs_quad_hill"),
        )

    @classmethod
    def from_json(cls, payload: str) -> DiagnosticSummary:
        return cls.from_dict(json.loads(payload))


@dataclass(frozen=True)
class FitReport:
    schema_version: str
    unit: str
    protein_conc: float
    n_points: int
    min_pos_conc: float
    max_conc: float
    has_zero_point: bool
    is_sorted: bool
    max_depletion_pct: float
    best_model: ModelName
    simple_hill: ModelFitResult
    williamson_quad: ModelFitResult
    quad_hill: ModelFitResult
    diagnostic: DiagnosticSummary

    def __post_init__(self) -> None:
        if self.schema_version != SCHEMA_VERSION:
            raise ValueError(
                f"Unsupported FitReport schema_version: {self.schema_version!r} (expected {SCHEMA_VERSION!r})."
            )
        if not isinstance(self.unit, str) or not self.unit.strip():
            raise ValueError("unit must be a non-empty string.")
        pt = _require_finite(self.protein_conc, "protein_conc")
        if pt <= 0.0:
            raise ValueError("protein_conc must be > 0.")
        object.__setattr__(self, "protein_conc", pt)
        n_pts = _require_int(self.n_points, "n_points")
        if n_pts < 4:
            raise ValueError("n_points must be >= 4.")
        object.__setattr__(self, "n_points", n_pts)
        min_pos = _require_finite(self.min_pos_conc, "min_pos_conc")
        max_c = _require_finite(self.max_conc, "max_conc")
        if min_pos <= 0.0 or max_c < min_pos:
            raise ValueError("min_pos_conc and max_conc must satisfy 0 < min_pos_conc <= max_conc.")
        object.__setattr__(self, "min_pos_conc", min_pos)
        object.__setattr__(self, "max_conc", max_c)
        if not isinstance(self.has_zero_point, bool) or not isinstance(self.is_sorted, bool):
            raise ValueError("has_zero_point and is_sorted must be booleans.")
        max_dep = _require_finite(self.max_depletion_pct, "max_depletion_pct")
        if max_dep < 0.0 or max_dep > 100.0:
            raise ValueError("max_depletion_pct must be in [0, 100].")
        object.__setattr__(self, "max_depletion_pct", max_dep)
        if not isinstance(self.best_model, ModelName):
            object.__setattr__(self, "best_model", ModelName(self.best_model))
        if not isinstance(self.simple_hill, ModelFitResult):
            raise ValueError("simple_hill must be a ModelFitResult.")
        if not isinstance(self.williamson_quad, ModelFitResult):
            raise ValueError("williamson_quad must be a ModelFitResult.")
        if not isinstance(self.quad_hill, ModelFitResult):
            raise ValueError("quad_hill must be a ModelFitResult.")
        if not isinstance(self.diagnostic, DiagnosticSummary):
            raise ValueError("diagnostic must be a DiagnosticSummary.")

    def to_dict(self) -> dict[str, Any]:
        return {
            "schema_version": self.schema_version,
            "unit": self.unit,
            "protein_conc": self.protein_conc,
            "n_points": self.n_points,
            "min_pos_conc": self.min_pos_conc,
            "max_conc": self.max_conc,
            "has_zero_point": self.has_zero_point,
            "is_sorted": self.is_sorted,
            "max_depletion_pct": self.max_depletion_pct,
            "best_model": self.best_model.value,
            "simple_hill": self.simple_hill.to_dict(),
            "williamson_quad": self.williamson_quad.to_dict(),
            "quad_hill": self.quad_hill.to_dict(),
            "diagnostic": self.diagnostic.to_dict(),
        }

    def to_json(self) -> str:
        return json.dumps(self.to_dict())

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> FitReport:
        if not isinstance(data, dict):
            raise ValueError("FitReport JSON must decode to a dict.")
        return cls(
            schema_version=data["schema_version"],
            unit=data["unit"],
            protein_conc=data["protein_conc"],
            n_points=data["n_points"],
            min_pos_conc=data["min_pos_conc"],
            max_conc=data["max_conc"],
            has_zero_point=data["has_zero_point"],
            is_sorted=data["is_sorted"],
            max_depletion_pct=data["max_depletion_pct"],
            best_model=ModelName(data["best_model"]),
            simple_hill=ModelFitResult.from_dict(data["simple_hill"]),
            williamson_quad=ModelFitResult.from_dict(data["williamson_quad"]),
            quad_hill=ModelFitResult.from_dict(data["quad_hill"]),
            diagnostic=DiagnosticSummary.from_dict(data["diagnostic"]),
        )

    @classmethod
    def from_json(cls, payload: str) -> FitReport:
        return cls.from_dict(json.loads(payload))


@dataclass(frozen=True)
class IndexedFitReport:
    index: int
    label: str
    report: FitReport

    def __post_init__(self) -> None:
        idx = _require_int(self.index, "index")
        if idx < 1:
            raise ValueError("index must be >= 1.")
        object.__setattr__(self, "index", idx)
        if not isinstance(self.label, str) or not self.label.strip():
            raise ValueError("label must be a non-empty string.")
        object.__setattr__(self, "label", self.label.strip())
        if not isinstance(self.report, FitReport):
            raise ValueError("report must be a FitReport instance.")

    def to_dict(self) -> dict[str, Any]:
        return {
            "index": self.index,
            "label": self.label,
            "report": self.report.to_dict(),
        }

    def to_json(self) -> str:
        return json.dumps(self.to_dict())

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> IndexedFitReport:
        if not isinstance(data, dict):
            raise ValueError("IndexedFitReport must decode from a dict.")
        return cls(
            index=data["index"],
            label=data["label"],
            report=FitReport.from_dict(data["report"]),
        )

    @classmethod
    def from_json(cls, payload: str) -> IndexedFitReport:
        return cls.from_dict(json.loads(payload))


@dataclass(frozen=True)
class ComparisonMetrics:
    kd_ratio_2_over_1: float
    delta_kd: float
    delta_hill_n: float
    delta_dmax: float
    same_unit: bool
    unit_1: str
    unit_2: str

    def __post_init__(self) -> None:
        object.__setattr__(
            self, "kd_ratio_2_over_1", _require_finite(self.kd_ratio_2_over_1, "kd_ratio_2_over_1")
        )
        object.__setattr__(self, "delta_kd", _require_finite(self.delta_kd, "delta_kd"))
        object.__setattr__(self, "delta_hill_n", _require_finite(self.delta_hill_n, "delta_hill_n"))
        object.__setattr__(self, "delta_dmax", _require_finite(self.delta_dmax, "delta_dmax"))
        if not isinstance(self.same_unit, bool):
            raise ValueError("same_unit must be a bool.")
        if not isinstance(self.unit_1, str) or not self.unit_1.strip():
            raise ValueError("unit_1 must be a non-empty string.")
        if not isinstance(self.unit_2, str) or not self.unit_2.strip():
            raise ValueError("unit_2 must be a non-empty string.")

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)

    def to_json(self) -> str:
        return json.dumps(self.to_dict())

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> ComparisonMetrics:
        if not isinstance(data, dict):
            raise ValueError("ComparisonMetrics must decode from a dict.")
        return cls(**data)

    @classmethod
    def from_json(cls, payload: str) -> ComparisonMetrics:
        return cls.from_dict(json.loads(payload))


@dataclass(frozen=True)
class ComparisonReport:
    schema_version: str
    curves: tuple[IndexedFitReport, ...]
    comparison: ComparisonMetrics | None = None

    def __post_init__(self) -> None:
        if self.schema_version != SCHEMA_VERSION:
            raise ValueError(
                f"Unsupported ComparisonReport schema_version: {self.schema_version!r} (expected {SCHEMA_VERSION!r})."
            )
        items = tuple(self.curves)
        if not (1 <= len(items) <= 2):
            raise ValueError(f"ComparisonReport requires 1 or 2 curves, got {len(items)}.")
        for pos, curve in enumerate(items):
            if not isinstance(curve, IndexedFitReport):
                raise ValueError("curves items must be IndexedFitReport instances.")
            if curve.index != pos + 1:
                raise ValueError(
                    f"ComparisonReport curve indices must be consecutive 1..={len(items)}."
                )
        object.__setattr__(self, "curves", items)
        if self.comparison is not None and not isinstance(self.comparison, ComparisonMetrics):
            raise ValueError("comparison must be ComparisonMetrics or None.")

    def to_dict(self) -> dict[str, Any]:
        return {
            "schema_version": self.schema_version,
            "curves": [c.to_dict() for c in self.curves],
            "comparison": self.comparison.to_dict() if self.comparison is not None else None,
        }

    def to_json(self) -> str:
        return json.dumps(self.to_dict())

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> ComparisonReport:
        if not isinstance(data, dict):
            raise ValueError("ComparisonReport must decode from a dict.")
        comp_raw = data.get("comparison")
        return cls(
            schema_version=data["schema_version"],
            curves=tuple(IndexedFitReport.from_dict(c) for c in data["curves"]),
            comparison=ComparisonMetrics.from_dict(comp_raw) if comp_raw is not None else None,
        )

    @classmethod
    def from_json(cls, payload: str) -> ComparisonReport:
        return cls.from_dict(json.loads(payload))


@dataclass(frozen=True)
class PresetDataset:
    id: str
    name: str
    subtitle: str
    protein_conc_um: float
    unit: str
    ligand_concs_um: tuple[float, ...]
    delta_shifts: tuple[float, ...]

    def __post_init__(self) -> None:
        if not isinstance(self.id, str) or not self.id.strip():
            raise ValueError("Preset id must be a non-empty string.")
        if not isinstance(self.name, str) or not self.name.strip():
            raise ValueError("Preset name must be a non-empty string.")
        if not isinstance(self.subtitle, str):
            raise ValueError("Preset subtitle must be a string.")
        TitrationInput(
            protein_conc_um=self.protein_conc_um,
            ligand_concs_um=tuple(self.ligand_concs_um),
            delta_shifts=tuple(self.delta_shifts),
            unit=self.unit,
        )
        object.__setattr__(self, "protein_conc_um", float(self.protein_conc_um))
        object.__setattr__(
            self, "ligand_concs_um", tuple(float(x) for x in self.ligand_concs_um)
        )
        object.__setattr__(self, "delta_shifts", tuple(float(x) for x in self.delta_shifts))

    def to_titration_input(self) -> TitrationInput:
        return TitrationInput(
            protein_conc_um=self.protein_conc_um,
            ligand_concs_um=self.ligand_concs_um,
            delta_shifts=self.delta_shifts,
            unit=self.unit,
        )

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> PresetDataset:
        return cls(
            id=data["id"],
            name=data["name"],
            subtitle=data["subtitle"],
            protein_conc_um=data["protein_conc_um"],
            unit=data["unit"],
            ligand_concs_um=tuple(data["ligand_concs_um"]),
            delta_shifts=tuple(data["delta_shifts"]),
        )


@dataclass(frozen=True)
class ComparisonPreset:
    id: str
    name: str
    subtitle: str
    curves: tuple[PresetDataset, ...]

    def __post_init__(self) -> None:
        if not isinstance(self.id, str) or not self.id.strip():
            raise ValueError("ComparisonPreset id must be a non-empty string.")
        if not isinstance(self.name, str) or not self.name.strip():
            raise ValueError("ComparisonPreset name must be a non-empty string.")
        if not isinstance(self.subtitle, str):
            raise ValueError("ComparisonPreset subtitle must be a string.")
        items = tuple(self.curves)
        if not (1 <= len(items) <= 2) or not all(isinstance(c, PresetDataset) for c in items):
            raise ValueError("ComparisonPreset requires 1 or 2 PresetDataset curves.")
        object.__setattr__(self, "curves", items)

    def to_comparison_input(self) -> ComparisonInput:
        return ComparisonInput(
            curves=tuple(
                IndexedTitrationInput(
                    index=pos + 1,
                    label=curve.name,
                    input=curve.to_titration_input(),
                )
                for pos, curve in enumerate(self.curves)
            )
        )

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> ComparisonPreset:
        return cls(
            id=data["id"],
            name=data["name"],
            subtitle=data["subtitle"],
            curves=tuple(PresetDataset.from_dict(c) for c in data["curves"]),
        )


def resolve_nmr_fit_binary(bin_path: str | None = None) -> str:
    if bin_path:
        return bin_path
    env_bin = os.environ.get("NMR_FIT_BIN")
    if env_bin:
        return env_bin

    repo_root = Path(__file__).resolve().parents[2]
    for candidate in (
        repo_root / "target" / "release" / "nmr-fit",
        repo_root / "target" / "debug" / "nmr-fit",
    ):
        if candidate.is_file() and os.access(candidate, os.X_OK):
            return str(candidate)

    which_bin = shutil.which("nmr-fit")
    if which_bin:
        return which_bin

    raise FileNotFoundError(
        "Could not find `nmr-fit` binary. Build with `cargo build --release -p nmr-cli` or set NMR_FIT_BIN."
    )


def fit_titration(
    titration: TitrationInput,
    config: FitConfig = FitConfig(),
    *,
    bin_path: str | None = None,
) -> FitReport:
    if not isinstance(titration, TitrationInput):
        raise ValueError("titration must be a TitrationInput instance.")
    if not isinstance(config, FitConfig):
        raise ValueError("config must be a FitConfig instance.")

    binary = resolve_nmr_fit_binary(bin_path)
    payload = json.dumps({"titration": titration.to_dict(), "config": config.to_dict()})
    proc = subprocess.run(
        [binary, "--stdin", "--format", "json"],
        input=payload,
        text=True,
        capture_output=True,
        check=False,
        timeout=30,
    )
    if proc.returncode != 0:
        msg = proc.stderr.strip() or proc.stdout.strip() or f"exit code {proc.returncode}"
        raise RuntimeError(f"nmr-fit failed: {msg}")
    return FitReport.from_json(proc.stdout)


def fit_comparison(
    comparison: ComparisonInput,
    config: FitConfig = FitConfig(),
    *,
    bin_path: str | None = None,
) -> ComparisonReport:
    if not isinstance(comparison, ComparisonInput):
        raise ValueError("comparison must be a ComparisonInput instance.")
    if not isinstance(config, FitConfig):
        raise ValueError("config must be a FitConfig instance.")

    binary = resolve_nmr_fit_binary(bin_path)
    payload = json.dumps({"comparison": comparison.to_dict(), "config": config.to_dict()})
    proc = subprocess.run(
        [binary, "--compare-stdin", "--format", "json"],
        input=payload,
        text=True,
        capture_output=True,
        check=False,
        timeout=30,
    )
    if proc.returncode != 0:
        msg = proc.stderr.strip() or proc.stdout.strip() or f"exit code {proc.returncode}"
        raise RuntimeError(f"nmr-fit --compare-stdin failed: {msg}")
    return ComparisonReport.from_json(proc.stdout)


def list_presets(*, bin_path: str | None = None) -> tuple[PresetDataset, ...]:
    binary = resolve_nmr_fit_binary(bin_path)
    proc = subprocess.run(
        [binary, "--list-presets", "--format", "json"],
        text=True,
        capture_output=True,
        check=False,
        timeout=30,
    )
    if proc.returncode != 0:
        msg = proc.stderr.strip() or proc.stdout.strip() or f"exit code {proc.returncode}"
        raise RuntimeError(f"nmr-fit --list-presets failed: {msg}")
    raw = json.loads(proc.stdout)
    return tuple(PresetDataset.from_dict(item) for item in raw)


def list_comparison_presets(*, bin_path: str | None = None) -> tuple[ComparisonPreset, ...]:
    binary = resolve_nmr_fit_binary(bin_path)
    proc = subprocess.run(
        [binary, "--list-comparison-presets", "--format", "json"],
        text=True,
        capture_output=True,
        check=False,
        timeout=30,
    )
    if proc.returncode != 0:
        msg = proc.stderr.strip() or proc.stdout.strip() or f"exit code {proc.returncode}"
        raise RuntimeError(f"nmr-fit --list-comparison-presets failed: {msg}")
    raw = json.loads(proc.stdout)
    return tuple(ComparisonPreset.from_dict(item) for item in raw)
