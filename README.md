# NMR CSP Ligand-Depletion Fitter

An open-source, offline-capable **NMR Chemical Shift Perturbation (CSP)** binding-isotherm and ligand-depletion fitting workbench built in pure Rust (`#![forbid(unsafe_code)]`) with a single-file WebAssembly browser app, a native CLI (`nmr-fit`), and a zero-dependency Python 3.10+ bridge.

**Live Web Workbench:** <https://zogentry.github.io/nmr-csp-fitter/>

---

## Why Ligand-Depletion Correction Matters

When total macromolecule concentration $[P]_t$ is comparable to or greater than the dissociation constant $K_d$, assuming $[L]_{\text{free}} \approx [L]_t$ in a standard Hill fit artificially steepens the binding transition and inflates the apparent Hill coefficient $n$ — mimicking positive cooperativity or ligand-induced aggregation on a completely clean 1:1 interaction.

**NMR CSP Ligand-Depletion Fitter** fits three nested physical models simultaneously to one or two titration curves side by side, enabling direct visual and quantitative comparison (e.g., depleted 1:1 binder vs. steep aggregator, same ligand at two $[P]_t$ concentrations, or tight vs. weak binders):

1. **Simple Hill (Non-Depleted)**
   $$\Delta\delta([L]_t) = \Delta\delta_{\max} \cdot \frac{[L]_t^n}{K_d^n + [L]_t^n}$$
2. **Williamson 1:1 Quadratic (Eq. 6, *Prog. Nucl. Magn. Reson. Spectrosc.* 2013, 73, 1–16)**
   $$\Delta\delta([L]_t) = \Delta\delta_{\max} \cdot \frac{([P]_t + [L]_t + K_d) - \sqrt{([P]_t + [L]_t + K_d)^2 - 4[P]_t[L]_t}}{2[P]_t}$$
   Evaluated in cancellation-free algebraic form for numerical stability across tight and weak affinity regimes.
3. **Depletion-Corrected Quad + Hill**
   $$[L]_{\text{free}} + [P]_t \cdot \frac{[L]_{\text{free}}^n}{K_d^n + [L]_{\text{free}}^n} = [L]_t \quad\Longrightarrow\quad \Delta\delta = \Delta\delta_{\max} \cdot \frac{[L]_{\text{free}}^n}{K_d^n + [L]_{\text{free}}^n}$$
   Solves exact $[L]_{\text{free}} \in [0, [L]_t]$ via safeguarded Newton–bisection inside multi-start Nelder–Mead + Levenberg–Marquardt optimization, with asymptotic standard errors and 95% confidence intervals from $(J^\top J)^{-1}$, plus $R^2$, RMSE, AICc, BIC, and $\Delta\text{AICc}$.

---

## Web Workbench Features

- **Side-by-Side 2-Curve Comparison (Preloaded on Startup):** Opens directly to a synthetic **Depletion vs. Aggregation** comparison pair (`#1` Clean 1:1 Depleted vs. `#2` Steep / Aggregator), plus two additional synthetic pairs (**Protein Conc. Control** and **Tight vs. Weak 1:1**) and 6 individual synthetic mock curves (`mock-1`..`mock-6`).
- **Segmented `#1` / `#2` Data Editor:** Switch seamlessly between Curve #1 and Curve #2 (or toggle single-curve mode), edit curve labels, $[P]_t$, concentration units (`µM`, `nM`, `mM`), separate columns, 2-column TSV/CSV paste, or drag-and-drop `.csv`/`.tsv` files with independent per-curve validation.
- **Shared-Axis Interactive SVG Plot & Synchronized Residuals:**
  - `Linear X` / `Log₁₀ X` (with broken-axis zero lane)
  - `Raw Δδ (ppm)` / `Normalized Δδ / Δδ_max` (fractional saturation overlay for curves with differing CSP amplitudes)
  - Independent model overlays (`Quad+Hill`, `Quad (n=1)`, `Simple Hill`)
  - Accessible dual markers (`#1` circle `●` teal, `#2` diamond `◆` coral) and hover crosshair readout (`#1.3`, $[L]_t$, $[L]_{\text{free}}$, % depletion, $\Delta\delta_{\text{obs}}$, $\Delta\delta_{\text{pred}}$, residuals)
- **Indexed Diagnostic Tables & Exports:**
  - Model Comparison table with `#1` / `#2` curve pills and best-model parsimony star (`★`)
  - Point-by-Point Depletion & Residual table with `All Curves` | `#1` | `#2` filters, `Input Order` | `Sorted [L]_t`, and `1.1`..`2.10` row indices
  - One-click **SVG**, **300-DPI PNG**, **CSV**, **JSON**, and **Markdown Summary** exports
- **100% Offline & Synthetic:** Compiles to a single self-contained `dist/index.html` with zero external runtime requests. All built-in presets are 100% synthetic data generated deterministically from exact physical equations plus `±0.002–0.003 ppm` synthetic noise.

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

# Fit a 2-curve comparison preset and export a normalized log-X SVG figure
./target/release/nmr-fit --compare-preset depletion-vs-aggregation \
  --format markdown \
  --svg comparison.svg --normalized --log-x

# Fit a single two-column CSV/TSV titration file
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

# Run a single-curve fit
inp = TitrationInput(
    protein_conc_um=50.0,
    ligand_concs_um=(0.0, 25.0, 50.0, 100.0, 200.0, 400.0, 600.0, 1000.0),
    delta_shifts=(0.0, 0.289, 0.491, 0.659, 0.742, 0.783, 0.796, 0.806),
    unit="µM",
)
report = fit_titration(inp)
print(report.quad_hill.kd.value, report.quad_hill.hill_n.value, report.diagnostic.badge)

# Run a 2-curve side-by-side comparison
pair = list_comparison_presets()[0]
cmp_input = ComparisonInput(
    curves=(
        IndexedTitrationInput(index=1, label=pair.curves[0].name, input=pair.curves[0].to_titration_input()),
        IndexedTitrationInput(index=2, label=pair.curves[1].name, input=pair.curves[1].to_titration_input()),
    )
)
cmp_report = fit_comparison(cmp_input)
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
