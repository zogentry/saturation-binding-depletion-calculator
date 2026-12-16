# Saturation-Binding Assay Ligand-Depletion Calculator

An open-source, offline-capable **direct saturation-binding isotherm and ligand-depletion calculator** built in pure Rust (`#![forbid(unsafe_code)]`) with a single-file WebAssembly browser workbench, a native CLI (`nmr-fit`), and a zero-dependency Python 3.10+ frozen-dataclass client.

**Live Web Workbench:** <https://zogentry.github.io/saturation-binding-depletion-calculator/>

---

## Hit Triage: Rescuing Potent 1:1 Hits vs. Flagging True Aggregators

When any direct saturation-binding assay is run at elevated target concentration $[P]_t$ ($[P]_t \gtrsim K_d$), **genuinely potent 1:1 tight binders** experience stoichiometric ligand depletion ($[L]_{\text{free}} \ll [L]_t$). Fitting a naive non-depleted Hill isotherm to total ligand concentration $[L]_t$ produces artificially steep apparent Hill slopes ($n_{\text{app}} \approx 1.5\text{–}2.2+$) and overestimates $K_d$.

- **The False-Negative Trap:** Standard Hill-slope filters ($n > 1.5$) misclassify these **true positives that are too potent for the binding regime** as colloidal aggregators or assay interference, discarding your best chemical matter.
- **Separating True False Positives:** **Real aggregators, nonspecific binders, and cooperative artifacts** remain steep ($n_{\text{corr}} > 1.5$) *even after* exact tight-binding ligand-depletion correction.

**Saturation-Binding Assay Ligand-Depletion Calculator** fits three nested physical models side by side to one or two titration curves simultaneously, immediately separating **rescued true potent 1:1 hits** ($n_{\text{corr}} \approx 1.0$) from **likely false positives / aggregators** ($n_{\text{corr}} > 1.5$).

### Supported Direct Saturation-Binding Assays

| Assay Technique | Typical Readout (`Signal / Assay Readout`) | Why Depletion Occurs |
| --- | --- | --- |
| **NMR CSP** (HSQC / 1D ligand- or protein-observed) | `Δδ (ppm) — NMR CSP` | High macromolecule concentrations ($[P]_t \approx 20\text{–}200\ \mu\text{M}$) exceed tight-binder $K_d$ |
| **Fluorescence Polarization / Anisotropy (FP/FA)** | `ΔmP — FP / Anisotropy` | Elevated receptor/probe concentrations compress dynamic range into stoichiometric regime |
| **MicroScale Thermophoresis (MST)** | `ΔFnorm (‰) — MST` | Labeled target concentration approaches or exceeds sub-$\mu\text{M}$ / low-nM $K_d$ |
| **SPR / BLI (Equilibrium Steady-State)** | `RU — SPR / BLI` | Solution-phase pre-equilibration or high-density surface titration with tight binders |
| **nanoDSF / Thermal Shift** | `Response (a.u.)` | Protein concentration ($1\text{–}20\ \mu\text{M}$) exceeds high-affinity ligand $K_d$ |
| **Direct Fluorescence / Tryptophan Quenching** | `RFU — Fluorescence` | Sensitivity floor requires target $[P]_t \gtrsim K_d$ |

---

## Physical Models & Equations

1. **Simple Hill (Non-Depleted Baseline)**
   $$R([L]_t) = R_{\max} \cdot \frac{[L]_t^n}{K_d^n + [L]_t^n}$$
   Assumes $[L]_{\text{free}} \approx [L]_t$. When $[P]_t \gtrsim K_d$, ligand depletion artificially steepens the binding curve and inflates apparent $n_{\text{app}}$.

2. **Exact 1:1 Tight-Binding Quadratic** — **Morrison (1969)** (*Biochim. Biophys. Acta* 185, 269–286) & **Williamson (2013)** (*Prog. Nucl. Magn. Reson. Spectrosc.* 73, 1–16, Eq. 6)
   $$R([L]_t) = R_{\max} \cdot \frac{([P]_t + [L]_t + K_d) - \sqrt{([P]_t + [L]_t + K_d)^2 - 4[P]_t[L]_t}}{2[P]_t}$$
   Evaluated in cancellation-free rationalized discriminant form for numerical stability across tight and weak affinity regimes.

3. **Depletion-Corrected Quad + Variable Hill**
   $$[L]_{\text{free}} + [P]_t \cdot \frac{[L]_{\text{free}}^n}{K_d^n + [L]_{\text{free}}^n} = [L]_t \quad\Longrightarrow\quad R = R_{\max} \cdot \frac{[L]_{\text{free}}^n}{K_d^n + [L]_{\text{free}}^n}$$
   Solves exact $[L]_{\text{free}} \in [0, [L]_t]$ via safeguarded Newton–bisection inside multi-start Nelder–Mead + Levenberg–Marquardt optimization, with asymptotic standard errors and 95% confidence intervals from $(J^\top J)^{-1}$, plus $R^2$, RMSE, AICc, BIC, and $\Delta\text{AICc}$.

---

## Web Workbench Features (`v1.2.0`)

- **Golden-Ratio One-Pager Slide (`TerraBind-Mint` + Progressive Disclosure):** Opens above the fold with a conclusion punchline, 2 concise triage bullets with status pills (`True 1:1 Hit — Rescued (n <= 1.15)` vs. `Likely False Positive / Aggregator`), a 4-row serif booktabs summary table, and a borderless L-frame SVG isotherm & residual canvas. Full data inputs (`Edit Data`), complete diagnostic tables (`Full Tables`), equations (`Methods`), and exports (`Export ▾`) stay cleanly tucked behind expandable drawers/menus until needed.
- **Preloaded Hit-Triage Scenarios:** Opens directly to **True Potent 1:1 vs. Aggregator** (`#1` potent 1:1 tight binder at $[P]_t = 50\ \mu\text{M},\ K_d = 2.5\ \mu\text{M}$ vs. `#2` true aggregator at $[P]_t = 50\ \mu\text{M},\ K_d = 55\ \mu\text{M},\ n = 2.00$). Also includes **Protein Conc. Control** ($[P]_t = 20$ vs. $100\ \mu\text{M}$ recovering identical $K_d = 35\ \mu\text{M}$), **Tight vs. Weak 1:1**, and 6 individual synthetic mock curves (`mock-1`..`mock-6`).
- **Signal / Assay Readout Selector:** Dynamically switches axis labels, booktabs headers, CSV, Markdown, and SVG exports across `Response (a.u.)`, `Δδ (ppm) — NMR CSP`, `ΔmP — FP / Anisotropy`, `ΔFnorm (‰) — MST`, `RU — SPR / BLI`, and `RFU — Fluorescence`.
- **Segmented `#1` / `#2` Data Editor (`Edit Data`):** Switch seamlessly between Curve `#1` and Curve `#2` (or toggle single-curve mode), edit curve labels, $[P]_t$, concentration units (`µM`, `nM`, `mM`), separate columns, 2-column TSV/CSV paste, or drag-and-drop `.csv`/`.tsv` files with independent per-curve validation.
- **Shared-Axis Interactive SVG Plot & Synchronized Residuals:**
  - `Linear X` / `Log₁₀ X` (with broken-axis zero lane)
  - `Raw Signal` / `Normalized R / R_max` (fractional saturation overlay for curves with differing signal amplitudes)
  - Independent model overlays (`Quad+Hill`, `Quad (n=1)`, `Simple Hill`)
  - Accessible dual markers (`#1` mint circle `●`, `#2` muted-coral diamond `◆`) and hover crosshair readout (`#1.3`, $[L]_t$, $[L]_{\text{free}}$, % depletion, $R_{\text{obs}}$, $R_{\text{pred}}$, residuals)
- **Full Tables & Exports (`Full Tables` / `Export ▾`):**
  - Complete Model Comparison table (`★`) and Point-by-Point Depletion & Residual table (`All Curves` | `#1` | `#2`, `Input Order` | `Sorted [L]_t`, indices `1.1`..`2.10`)
  - Publication **SVG**, **300-DPI PNG**, **CSV**, **JSON**, and **Markdown Summary** exports
- **100% Offline & Synthetic:** Compiles to a single self-contained `dist/index.html` with zero external runtime requests. All built-in presets are 100% synthetic data generated deterministically from exact physical equations plus `±0.0025` synthetic noise.

---

## CLI (`nmr-fit`)

Build the native CLI:

```bash
cargo build --locked --release -p nmr-cli
```

Examples:

```bash
# List built-in synthetic comparison pairs or individual mock curves
./target/release/nmr-fit --list-comparison-presets --format markdown
./target/release/nmr-fit --list-presets --format table

# Fit the default hit-triage comparison preset and export a normalized log-X SVG figure
./target/release/nmr-fit --compare-preset depletion-vs-aggregation \
  --format markdown \
  --svg comparison.svg --normalized --log-x

# Fit a single two-column CSV/TSV titration file ([L]_t, signal)
./target/release/nmr-fit --csv titration.csv --pt 50 --unit µM --format table --svg fit.svg

# Fit a custom 1- or 2-curve ComparisonInput JSON payload from file or stdin
./target/release/nmr-fit --compare-input comparison.json --format json
```

---

## Python 3.10+ Bridge (`nmr_csp_fitter`)

Zero external runtime dependencies (pure Python standard library with `@dataclass(frozen=True)` validated models communicating with `nmr-fit` over JSON):

```python
from nmr_csp_fitter import (
    ComparisonInput,
    IndexedTitrationInput,
    TitrationInput,
    fit_comparison,
    fit_titration,
    list_comparison_presets,
)

# Run a single-curve fit (works for any saturation-binding readout: a.u., Δδ, ΔmP, RU, RFU)
inp = TitrationInput(
    protein_conc_um=50.0,
    ligand_concs_um=(0.0, 12.5, 25.0, 40.0, 55.0, 80.0, 125.0, 250.0, 500.0, 1000.0),
    delta_shifts=(0.0, 0.203, 0.394, 0.592, 0.713, 0.785, 0.814, 0.836, 0.843, 0.848),
    unit="µM",
)
report = fit_titration(inp)
print(report.quad_hill.kd.value, report.quad_hill.hill_n.value, report.diagnostic.badge)

# Run a 2-curve side-by-side hit-triage comparison
pair = list_comparison_presets()[0]
cmp_input = ComparisonInput(
    curves=(
        IndexedTitrationInput(index=1, label=pair.curves[0].name, input=pair.curves[0].to_titration_input()),
        IndexedTitrationInput(index=2, label=pair.curves[1].name, input=pair.curves[1].to_titration_input()),
    )
)
cmp_report = fit_comparison(cmp_input)
print("Curve #1:", cmp_report.curves[0].report.diagnostic.badge)
print("Curve #2:", cmp_report.curves[1].report.diagnostic.badge)
print("Kd ratio (#2/#1):", cmp_report.comparison.kd_ratio_2_over_1)
print("Delta Hill n:", cmp_report.comparison.delta_hill_n)
```

Set `NMR_FIT_BIN=/path/to/nmr-fit` if the binary is not on `PATH` or in `target/release/nmr-fit`.

---

## Build & Verification

Prerequisites: Rust stable (with `rustfmt`, `clippy`, and `wasm32-unknown-unknown` target), Node.js 22+, Python 3.10+ (`pytest` for bridge tests), and optionally `wasm-opt` (Binaryen) for extra WASM size reduction.

```bash
# 1. Rust formatting, native & wasm32 Clippy, and unit tests
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo clippy --locked -p nmr-wasm --target wasm32-unknown-unknown --lib -- -D warnings
cargo test --locked --workspace

# 2. Native CLI & Python frozen-dataclass bridge tests
cargo build --locked --release -p nmr-cli
NMR_FIT_BIN="$PWD/target/release/nmr-fit" PYTHONPATH=python pytest -v tests/test_python_bridge.py

# 3. Build single-file offline HTML/WASM bundle (dist/index.html)
node scripts/build.mjs

# 4. Run headless Playwright browser E2E test suite against dist/index.html
node tests/ui-e2e.mjs
```

---

## Workspace Layout

```text
crates/
  nmr-core/    Pure Rust solver, validation, synthetic presets, and SVG renderer
  nmr-cli/     Native CLI binary (`nmr-fit`) supporting single & comparison fits
  nmr-wasm/    wasm-bindgen entrypoints for browser execution
python/
  nmr_csp_fitter/  Pure-stdlib frozen-dataclass Python client
web/
  index.html, styles.css, plot.js, app.js  Side-by-side browser workbench
scripts/
  rust.mjs, build.mjs, wasm-bindings/      WASM build + offline single-file bundler
tests/
  test_python_bridge.py, ui-e2e.mjs        Python bridge & Playwright UI E2E tests
```

## License

MIT — see [LICENSE](LICENSE).
