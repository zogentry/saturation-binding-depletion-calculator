use crate::models::{
    ComparisonCurveSamples, ComparisonInput, ComparisonMetrics, ComparisonReport, CurvePoint,
    CurveSamples, DiagnosticSeverity, DiagnosticSummary, FitConfig, FitReport, IndexedCurveSamples,
    IndexedFitReport, ModelFitResult, ModelName, ParameterEstimate, PointDiagnostic,
    TitrationInput, ValidationError, SCHEMA_VERSION,
};

const T_CRIT_95: [f64; 31] = [
    f64::NAN,
    12.706_204_736_4, // df = 1
    4.302_652_729_9,  // df = 2
    3.182_446_305_3,  // df = 3
    2.776_445_105_2,  // df = 4
    2.570_581_836_6,  // df = 5
    2.446_911_848_8,  // df = 6
    2.364_624_251_6,  // df = 7
    2.306_004_135_2,  // df = 8
    2.262_157_162_8,  // df = 9
    2.228_138_852_0,  // df = 10
    2.200_985_160_1,  // df = 11
    2.178_812_829_7,  // df = 12
    2.160_368_656_5,  // df = 13
    2.144_786_687_9,  // df = 14
    2.131_449_545_6,  // df = 15
    2.119_905_299_2,  // df = 16
    2.109_815_577_8,  // df = 17
    2.100_922_040_2,  // df = 18
    2.093_024_054_4,  // df = 19
    2.085_963_447_3,  // df = 20
    2.079_613_844_7,  // df = 21
    2.073_873_067_9,  // df = 22
    2.068_657_610_4,  // df = 23
    2.063_898_561_6,  // df = 24
    2.059_538_552_8,  // df = 25
    2.055_529_438_6,  // df = 26
    2.051_830_516_5,  // df = 27
    2.048_407_141_8,  // df = 28
    2.045_229_642_1,  // df = 29
    2.042_272_456_3,  // df = 30
];

/// Exact two-tailed 95% Student's t critical value t_{0.975, dof}.
pub fn t_critical_95(dof: usize) -> f64 {
    if dof == 0 {
        return f64::NAN;
    }
    if dof <= 30 {
        return T_CRIT_95[dof];
    }
    let df = dof as f64;
    let z = 1.959_963_984_540_054_f64;
    let z2 = z * z;
    let z3 = z2 * z;
    let z5 = z3 * z2;
    let z7 = z5 * z2;
    let z9 = z7 * z2;
    let g1 = (z3 + z) / 4.0;
    let g2 = (5.0 * z5 + 16.0 * z3 + 3.0 * z) / 96.0;
    let g3 = (3.0 * z7 + 19.0 * z5 + 17.0 * z3 - 15.0 * z) / 384.0;
    let g4 = (79.0 * z9 + 776.0 * z7 + 1482.0 * z5 - 1920.0 * z3 - 945.0 * z) / 92_160.0;
    z + g1 / df + g2 / (df * df) + g3 / df.powi(3) + g4 / df.powi(4)
}

/// Overflow-safe fractional saturation L^n / (Kd^n + L^n).
pub fn hill_fraction(l: f64, kd: f64, n: f64) -> f64 {
    if !l.is_finite() || l <= 0.0 {
        return 0.0;
    }
    if !kd.is_finite() || kd <= 0.0 {
        return 1.0;
    }
    if !n.is_finite() || n <= 0.0 {
        return 0.5;
    }
    if l >= kd {
        let ratio = kd / l;
        1.0 / (1.0 + ratio.powf(n))
    } else {
        let ratio = l / kd;
        let term = ratio.powf(n);
        term / (1.0 + term)
    }
}

/// Standard non-depleted Hill binding isotherm: dmax * L^n / (Kd^n + L^n).
pub fn simple_hill(l: f64, kd: f64, n: f64, dmax: f64) -> f64 {
    dmax * hill_fraction(l, kd, n)
}

/// Exact 1:1 quadratic binding isotherm with ligand depletion
/// (Williamson, Prog. Nucl. Magn. Reson. Spectrosc. 2013, 73, 1-16, Eq. 6):
///   dmax * ((Pt + Lt + Kd) - sqrt((Pt + Lt + Kd)^2 - 4*Pt*Lt)) / (2*Pt)
/// Evaluated via cancellation-free rationalized discriminant form.
pub fn williamson_quad(lt: f64, pt: f64, kd: f64, dmax: f64) -> f64 {
    if !lt.is_finite() || lt <= 0.0 {
        return 0.0;
    }
    if !pt.is_finite() || pt <= 0.0 {
        return dmax * hill_fraction(lt, kd, 1.0);
    }
    if !kd.is_finite() || kd <= 0.0 {
        return dmax * (lt / pt).min(1.0);
    }
    let b = pt + lt + kd;
    let diff = pt - lt;
    let disc = (diff * diff + kd * (2.0 * (pt + lt) + kd)).max(0.0);
    let theta = (2.0 * lt) / (b + disc.sqrt());
    dmax * theta
}

/// Numerically robust solver for free ligand concentration Lf in [0, Lt] satisfying:
///   Lf + Pt * (Lf^n / (Kd^n + Lf^n)) = Lt
pub fn solve_lfree(lt: f64, pt: f64, kd: f64, n: f64, tol: f64, max_iter: usize) -> f64 {
    if !lt.is_finite() || lt <= 0.0 {
        return 0.0;
    }
    if !pt.is_finite() || pt <= 0.0 {
        return lt;
    }
    if !kd.is_finite() || kd <= 0.0 {
        return (lt - pt).max(0.0);
    }
    if !n.is_finite() || n <= 0.0 {
        return (lt - 0.5 * pt).max(0.0);
    }

    let eval_fn = |lf: f64| -> f64 {
        let theta = hill_fraction(lf, kd, n);
        (pt * theta - lt) + lf
    };

    let mut lo = (lt - pt).max(0.0);
    let mut hi = lt;

    if lt < pt {
        let ratio = lt / (pt - lt);
        let upper_bound = kd * ratio.powf(1.0 / n);
        if upper_bound.is_finite()
            && upper_bound > lo
            && upper_bound < hi
            && eval_fn(upper_bound) >= 0.0
        {
            hi = upper_bound;
        }
    }

    let flo = eval_fn(lo);
    if flo == 0.0 {
        return lo;
    }
    let fhi = eval_fn(hi);
    if fhi == 0.0 {
        return hi;
    }
    if flo > 0.0 {
        return lo;
    }
    if fhi < 0.0 {
        return hi;
    }

    let mut x = if lo > 0.0 {
        0.5 * (lo + hi)
    } else {
        let geom = (kd * hi).sqrt();
        if geom > lo && geom < hi {
            geom
        } else {
            0.5 * (lo + hi)
        }
    };

    let mut dx_old = hi - lo;
    let mut dx = dx_old;

    let eval_fn_deriv = |lf: f64| -> (f64, f64) {
        let theta = hill_fraction(lf, kd, n);
        let f = (pt * theta - lt) + lf;
        let df = if lf > 0.0 {
            1.0 + pt * (n / lf) * theta * (1.0 - theta)
        } else {
            1.0
        };
        (f, df)
    };

    let (mut fx, mut dfx) = eval_fn_deriv(x);
    if fx == 0.0 {
        return x;
    }
    if fx < 0.0 {
        lo = x;
    } else {
        hi = x;
    }

    for _ in 0..max_iter {
        let rel_tol = tol * x.max(1e-300);
        if (hi - lo).abs() <= rel_tol || fx.abs() <= 1e-15 * lt {
            return x;
        }

        let out_of_range = ((x - hi) * dfx - fx) * ((x - lo) * dfx - fx) > 0.0;
        let slow_decrease = (2.0 * fx).abs() > (dx_old * dfx).abs();

        if out_of_range || slow_decrease || !dfx.is_finite() || dfx <= 0.0 {
            dx_old = dx;
            dx = 0.5 * (hi - lo);
            x = lo + dx;
            if (x - lo).abs() == 0.0 {
                return x;
            }
        } else {
            dx_old = dx;
            dx = fx / dfx;
            let prev = x;
            x -= dx;
            if (x - prev).abs() == 0.0 || x <= lo || x >= hi {
                dx = 0.5 * (hi - lo);
                x = lo + dx;
            }
        }

        (fx, dfx) = eval_fn_deriv(x);
        if fx == 0.0 {
            return x;
        }
        if fx < 0.0 {
            lo = x;
        } else {
            hi = x;
        }
        if dx.abs() <= rel_tol && fx.abs() <= tol * lt {
            return x;
        }
    }

    0.5 * (lo + hi)
}

/// Depletion-corrected Quadratic + Hill prediction:
/// solves [L]_free from mass balance, then evaluates dmax * Lf^n / (Kd^n + Lf^n).
pub fn quad_hill_predict(
    lt: f64,
    pt: f64,
    kd: f64,
    n: f64,
    dmax: f64,
    tol: f64,
    max_iter: usize,
) -> f64 {
    if !lt.is_finite() || lt <= 0.0 {
        return 0.0;
    }
    let lf = solve_lfree(lt, pt, kd, n, tol, max_iter);
    dmax * hill_fraction(lf, kd, n)
}

pub fn format_significant(value: f64, digits: usize) -> String {
    if !value.is_finite() {
        return "—".to_owned();
    }
    if value == 0.0 {
        return "0".to_owned();
    }
    let abs = value.abs();
    if !(0.001..100_000.0).contains(&abs) {
        return format!("{value:.prec$e}", prec = digits.saturating_sub(1));
    }
    let order = abs.log10().floor() as i32;
    let shift = digits as i32 - 1 - order;
    let factor = 10.0_f64.powi(shift);
    let rounded = (value * factor).round() / factor;
    let decimals = shift.max(0) as usize;
    let s = format!("{rounded:.decimals$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        s
    }
}

struct NormalizedContext<'a> {
    input: &'a TitrationInput,
    config: &'a FitConfig,
    conc_scale: f64,
    y_scale: f64,
    concs_norm: Vec<f64>,
    shifts_norm: Vec<f64>,
    pt_norm: f64,
    min_pos_conc: f64,
    max_conc: f64,
    min_pos_norm: f64,
    max_conc_norm: f64,
    ec50_norm: f64,
    log_kd_min: f64,
    log_kd_max: f64,
    log_n_min: f64,
    log_n_max: f64,
    dmax_min: f64,
    dmax_max: f64,
    has_zero_point: bool,
    is_sorted: bool,
}

impl<'a> NormalizedContext<'a> {
    fn new(input: &'a TitrationInput, config: &'a FitConfig) -> Result<Self, ValidationError> {
        config.validate()?;
        let concs = input.ligand_concs_um();
        let shifts = input.delta_shifts();
        let pt = input.protein_conc_um();

        let pos_concs: Vec<f64> = concs.iter().copied().filter(|&c| c > 0.0).collect();
        let min_pos_conc = pos_concs.iter().copied().fold(f64::INFINITY, f64::min);
        let max_conc = pos_concs.iter().copied().fold(0.0_f64, f64::max);
        let has_zero_point = concs.contains(&0.0);
        let is_sorted = concs.windows(2).all(|w| w[1] >= w[0]);

        let log_sum: f64 = pos_concs.iter().map(|c| c.ln()).sum();
        let conc_scale = (log_sum / pos_concs.len() as f64).exp();
        let y_scale = shifts.iter().map(|y| y.abs()).fold(1e-12_f64, f64::max);

        let concs_norm: Vec<f64> = concs.iter().map(|&c| c / conc_scale).collect();
        let shifts_norm: Vec<f64> = shifts.iter().map(|&y| y / y_scale).collect();
        let pt_norm = pt / conc_scale;
        let min_pos_norm = min_pos_conc / conc_scale;
        let max_conc_norm = max_conc / conc_scale;
        let ec50_norm = estimate_ec50_norm(&concs_norm, &shifts_norm);

        Ok(Self {
            input,
            config,
            conc_scale,
            y_scale,
            concs_norm,
            shifts_norm,
            pt_norm,
            min_pos_conc,
            max_conc,
            min_pos_norm,
            max_conc_norm,
            ec50_norm,
            log_kd_min: (min_pos_norm * config.kd_min_factor).ln(),
            log_kd_max: (max_conc_norm * config.kd_max_factor).ln(),
            log_n_min: config.n_min.ln(),
            log_n_max: config.n_max.ln(),
            dmax_min: config.dmax_min_factor,
            dmax_max: config.dmax_max_factor,
            has_zero_point,
            is_sorted,
        })
    }
}

fn estimate_ec50_norm(concs_norm: &[f64], shifts_norm: &[f64]) -> f64 {
    let mut pairs: Vec<(f64, f64)> = concs_norm
        .iter()
        .copied()
        .zip(shifts_norm.iter().copied())
        .collect();
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));

    let max_y = pairs.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    let half_y = 0.5 * max_y;
    for w in pairs.windows(2) {
        let (c0, y0) = w[0];
        let (c1, y1) = w[1];
        if y1 >= half_y && y0 <= half_y && c1 > 0.0 {
            let dy = y1 - y0;
            if dy > 0.0 {
                let frac = (half_y - y0) / dy;
                let est = c0 + frac * (c1 - c0);
                if est > 0.0 {
                    return est;
                }
            }
            return c1;
        }
    }
    pairs.iter().find(|p| p.0 > 0.0).map(|p| p.0).unwrap_or(1.0)
}

fn optimal_dmax(shifts: &[f64], unit_preds: &[f64], dmax_min: f64, dmax_max: f64) -> f64 {
    let mut num = 0.0;
    let mut den = 0.0;
    for (&y, &f) in shifts.iter().zip(unit_preds.iter()) {
        num += y * f;
        den += f * f;
    }
    if !den.is_finite() || den <= 0.0 {
        return 1.0;
    }
    (num / den).clamp(dmax_min, dmax_max)
}

#[derive(Clone)]
struct GridCandidate {
    dmax: f64,
    log_kd: f64,
    log_n: f64,
    rss: f64,
}

fn build_kd_grid(ctx: &NormalizedContext<'_>, include_pt: bool) -> Vec<f64> {
    let lo = (ctx.min_pos_norm * 1e-4).ln();
    let hi = (ctx.max_conc_norm * 50.0).ln();
    let count = ctx.config.kd_grid_size;
    let mut kds = Vec::with_capacity(count + 8);
    for i in 0..count {
        let t = i as f64 / (count - 1) as f64;
        kds.push((lo + t * (hi - lo)).exp());
    }
    let mut extras = vec![ctx.ec50_norm, 0.5 * ctx.ec50_norm, 2.0 * ctx.ec50_norm];
    if include_pt && ctx.pt_norm > 0.0 {
        extras.extend([
            ctx.pt_norm,
            0.5 * ctx.pt_norm,
            0.1 * ctx.pt_norm,
            0.02 * ctx.pt_norm,
            2.0 * ctx.pt_norm,
        ]);
    }
    for val in extras {
        if val.is_finite()
            && val > ctx.min_pos_norm * ctx.config.kd_min_factor
            && val < ctx.max_conc_norm * ctx.config.kd_max_factor
        {
            kds.push(val);
        }
    }
    kds.sort_by(|a, b| a.total_cmp(b));
    let mut deduped = Vec::with_capacity(kds.len());
    for k in kds {
        if deduped.last().is_none_or(|&prev| k / prev > 1.04) {
            deduped.push(k);
        }
    }
    deduped
}

fn select_diverse_candidates(
    mut candidates: Vec<GridCandidate>,
    max_count: usize,
    min_log_dist: f64,
) -> Vec<GridCandidate> {
    candidates.sort_by(|a, b| a.rss.total_cmp(&b.rss));
    let mut picked: Vec<GridCandidate> = Vec::with_capacity(max_count);
    let mut used = vec![false; candidates.len()];

    for (idx, cand) in candidates.iter().enumerate() {
        let too_close = picked.iter().any(|p| {
            let dk = cand.log_kd - p.log_kd;
            let dn = cand.log_n - p.log_n;
            dk.hypot(dn) < min_log_dist
        });
        if !too_close {
            picked.push(cand.clone());
            used[idx] = true;
            if picked.len() >= max_count {
                return picked;
            }
        }
    }
    for (idx, cand) in candidates.into_iter().enumerate() {
        if picked.len() >= max_count {
            break;
        }
        if !used[idx] {
            picked.push(cand);
        }
    }
    picked
}

fn nelder_mead<F>(
    objective: &F,
    start: &[f64],
    initial_steps: &[f64],
    max_iter: usize,
    tol: f64,
) -> (Vec<f64>, f64)
where
    F: Fn(&[f64]) -> f64,
{
    let dim = start.len();
    let mut simplex: Vec<(Vec<f64>, f64)> = Vec::with_capacity(dim + 1);
    simplex.push((start.to_vec(), objective(start)));
    for i in 0..dim {
        let mut pt = start.to_vec();
        pt[i] += initial_steps[i];
        let val = objective(&pt);
        simplex.push((pt, val));
    }

    let alpha = 1.0;
    let gamma = 2.0;
    let rho = 0.5;
    let sigma = 0.5;

    for _ in 0..max_iter {
        simplex.sort_by(|a, b| a.1.total_cmp(&b.1));

        let mut max_spread = 0.0_f64;
        for i in 1..=dim {
            for j in 0..dim {
                max_spread = max_spread.max((simplex[i].0[j] - simplex[0].0[j]).abs());
            }
        }
        let f_spread = (simplex[dim].1 - simplex[0].1).abs();
        let f_scale = simplex[0].1.abs().max(1.0);
        if max_spread < tol && f_spread <= tol * f_scale {
            break;
        }

        let mut centroid = vec![0.0; dim];
        for vertex in simplex.iter().take(dim) {
            for (j, c) in centroid.iter_mut().enumerate() {
                *c += vertex.0[j];
            }
        }
        for c in &mut centroid {
            *c /= dim as f64;
        }

        let xr: Vec<f64> = (0..dim)
            .map(|j| centroid[j] + alpha * (centroid[j] - simplex[dim].0[j]))
            .collect();
        let fr = objective(&xr);

        if fr >= simplex[0].1 && fr < simplex[dim - 1].1 {
            simplex[dim] = (xr, fr);
            continue;
        }

        if fr < simplex[0].1 {
            let xe: Vec<f64> = (0..dim)
                .map(|j| centroid[j] + gamma * (xr[j] - centroid[j]))
                .collect();
            let fe = objective(&xe);
            simplex[dim] = if fe < fr { (xe, fe) } else { (xr, fr) };
            continue;
        }

        if fr < simplex[dim].1 {
            let xoc: Vec<f64> = (0..dim)
                .map(|j| centroid[j] + rho * (xr[j] - centroid[j]))
                .collect();
            let foc = objective(&xoc);
            if foc <= fr {
                simplex[dim] = (xoc, foc);
                continue;
            }
        } else {
            let xic: Vec<f64> = (0..dim)
                .map(|j| centroid[j] + rho * (simplex[dim].0[j] - centroid[j]))
                .collect();
            let fic = objective(&xic);
            if fic < simplex[dim].1 {
                simplex[dim] = (xic, fic);
                continue;
            }
        }

        let best = simplex[0].0.clone();
        for vertex in simplex.iter_mut().skip(1) {
            for (j, val) in vertex.0.iter_mut().enumerate() {
                *val = best[j] + sigma * (*val - best[j]);
            }
            vertex.1 = objective(&vertex.0);
        }
    }

    simplex.sort_by(|a, b| a.1.total_cmp(&b.1));
    simplex.into_iter().next().unwrap()
}

fn solve_symmetric_linear(a: &[Vec<f64>], b: &[f64]) -> Option<Vec<f64>> {
    let n = b.len();
    let mut mat: Vec<Vec<f64>> = a
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let mut r = row.clone();
            r.push(b[i]);
            r
        })
        .collect();

    for col in 0..n {
        let mut pivot_row = col;
        let mut max_val = mat[col][col].abs();
        for (r, row) in mat.iter().enumerate().skip(col + 1) {
            let val = row[col].abs();
            if val > max_val {
                max_val = val;
                pivot_row = r;
            }
        }
        if !max_val.is_finite() || max_val <= 1e-14 {
            return None;
        }
        if pivot_row != col {
            mat.swap(col, pivot_row);
        }
        let pivot = mat[col][col];
        let pivot_slice = mat[col][col..=n].to_vec();
        for row in mat.iter_mut().skip(col + 1) {
            let factor = row[col] / pivot;
            for (offset, pv) in pivot_slice.iter().enumerate() {
                row[col + offset] -= factor * pv;
            }
        }
    }

    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let mut sum = mat[i][n];
        for j in (i + 1)..n {
            sum -= mat[i][j] * x[j];
        }
        x[i] = sum / mat[i][i];
    }
    Some(x)
}

fn invert_matrix(a: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let n = a.len();
    let mut aug: Vec<Vec<f64>> = a
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let mut full = row.clone();
            full.resize(2 * n, 0.0);
            full[n + i] = 1.0;
            full
        })
        .collect();

    for col in 0..n {
        let mut pivot_row = col;
        let mut max_val = aug[col][col].abs();
        for (r, row) in aug.iter().enumerate().skip(col + 1) {
            let val = row[col].abs();
            if val > max_val {
                max_val = val;
                pivot_row = r;
            }
        }
        if !max_val.is_finite() || max_val <= 1e-12 {
            return None;
        }
        if pivot_row != col {
            aug.swap(col, pivot_row);
        }
        let pivot = aug[col][col];
        for val in &mut aug[col] {
            *val /= pivot;
        }
        let pivot_row_vals = aug[col].clone();
        for (r, row) in aug.iter_mut().enumerate() {
            if r == col {
                continue;
            }
            let factor = row[col];
            for (c, pv) in pivot_row_vals.iter().enumerate() {
                row[c] -= factor * pv;
            }
        }
    }

    Some(aug.into_iter().map(|row| row[n..].to_vec()).collect())
}

fn compute_jacobian<F>(predict_vec: &F, params: &[f64], rel_step: f64) -> Vec<Vec<f64>>
where
    F: Fn(&[f64]) -> Vec<f64>,
{
    let n_params = params.len();
    let base = predict_vec(params);
    let n_obs = base.len();
    let mut jac = vec![vec![0.0; n_params]; n_obs];

    for j in 0..n_params {
        let val = params[j];
        let h = (rel_step * val.abs()).max(1e-9);
        let mut p_plus = params.to_vec();
        let mut p_minus = params.to_vec();
        p_plus[j] = val + h;
        p_minus[j] = val - h;
        let y_plus = predict_vec(&p_plus);
        let y_minus = predict_vec(&p_minus);
        let denom = 2.0 * h;
        for i in 0..n_obs {
            jac[i][j] = (y_plus[i] - y_minus[i]) / denom;
        }
    }
    jac
}

fn polish_levenberg_marquardt<F, C>(
    predict_vec: &F,
    shifts_norm: &[f64],
    init_vec: &[f64],
    clamp_vec: &C,
    max_iter: usize,
    initial_lambda: f64,
) -> Vec<f64>
where
    F: Fn(&[f64]) -> Vec<f64>,
    C: Fn(&[f64]) -> Vec<f64>,
{
    let mut vec = clamp_vec(init_vec);
    let eval_rss = |v: &[f64]| -> (f64, Vec<f64>) {
        let preds = predict_vec(v);
        let mut rss = 0.0;
        let mut res = Vec::with_capacity(preds.len());
        for (&y, &p) in shifts_norm.iter().zip(preds.iter()) {
            let r = y - p;
            rss += r * r;
            res.push(r);
        }
        (rss, res)
    };

    let (mut rss, mut res) = eval_rss(&vec);
    let mut lambda = initial_lambda;
    let dim = vec.len();

    for _ in 0..max_iter {
        let jac = compute_jacobian(predict_vec, &vec, 1e-6);
        let mut h = vec![vec![0.0; dim]; dim];
        let mut g = vec![0.0; dim];

        for a in 0..dim {
            let mut ga = 0.0;
            for (i, &ri) in res.iter().enumerate() {
                ga += jac[i][a] * ri;
            }
            g[a] = ga;
            for b in a..dim {
                let mut hab = 0.0;
                for row in &jac {
                    hab += row[a] * row[b];
                }
                h[a][b] = hab;
                h[b][a] = hab;
            }
        }

        let mut damped = h.clone();
        for (i, row) in damped.iter_mut().enumerate() {
            row[i] += lambda * h[i][i].max(1e-8);
        }

        let Some(step) = solve_symmetric_linear(&damped, &g) else {
            lambda *= 10.0;
            if lambda > 1e12 {
                break;
            }
            continue;
        };

        let raw_cand: Vec<f64> = vec.iter().zip(step.iter()).map(|(v, s)| v + s).collect();
        let candidate = clamp_vec(&raw_cand);
        let (cand_rss, cand_res) = eval_rss(&candidate);

        if cand_rss < rss {
            let rel_improve = (rss - cand_rss) / rss.max(1e-30);
            let max_step = step.iter().map(|s| s.abs()).fold(0.0_f64, f64::max);
            vec = candidate;
            rss = cand_rss;
            res = cand_res;
            lambda = (lambda * 0.3).max(1e-10);
            if rel_improve < 1e-13 && max_step < 1e-10 {
                break;
            }
        } else {
            lambda *= 5.0;
            if lambda > 1e12 {
                break;
            }
        }
    }

    vec
}

fn compute_scaled_ses<F>(
    predict_phys: &F,
    phys_params: &[f64],
    shifts_norm: &[f64],
    rss_norm: f64,
    dof: usize,
    rel_step: f64,
) -> (Vec<Option<f64>>, bool)
where
    F: Fn(&[f64]) -> Vec<f64>,
{
    let p = phys_params.len();
    if dof < 1 {
        return (vec![None; p], false);
    }
    if rss_norm == 0.0 {
        return (vec![Some(0.0); p], true);
    }

    let n_obs = shifts_norm.len();
    let mut jac = vec![vec![0.0; p]; n_obs];

    for j in 0..p {
        let val = phys_params[j];
        let h = (0.1 * val.abs()).min((rel_step * val.abs()).max(1e-10));
        let mut p_plus = phys_params.to_vec();
        let mut p_minus = phys_params.to_vec();
        p_plus[j] = val + h;
        p_minus[j] = (val - h).max(1e-15);
        let y_plus = predict_phys(&p_plus);
        let y_minus = predict_phys(&p_minus);
        let span = p_plus[j] - p_minus[j];
        for i in 0..n_obs {
            jac[i][j] = (y_plus[i] - y_minus[i]) / span;
        }
    }

    let mut col_norms = vec![0.0; p];
    for j in 0..p {
        let sum_sq: f64 = jac.iter().map(|row| row[j] * row[j]).sum();
        col_norms[j] = sum_sq.sqrt();
        if !col_norms[j].is_finite() || col_norms[j] <= 1e-14 {
            return (vec![None; p], false);
        }
    }

    let mut h_scaled = vec![vec![0.0; p]; p];
    for a in 0..p {
        for b in a..p {
            let dot: f64 = jac
                .iter()
                .map(|row| (row[a] / col_norms[a]) * (row[b] / col_norms[b]))
                .sum();
            h_scaled[a][b] = dot;
            h_scaled[b][a] = dot;
        }
    }

    let Some(inv_scaled) = invert_matrix(&h_scaled) else {
        return (vec![None; p], false);
    };

    let s2 = rss_norm / dof as f64;
    let mut ses = Vec::with_capacity(p);
    let mut all_ok = true;
    for j in 0..p {
        let diag = inv_scaled[j][j];
        if diag.is_finite() && diag >= 0.0 {
            let err = (s2 * diag).sqrt() / col_norms[j];
            if err.is_finite() {
                ses.push(Some(err));
            } else {
                ses.push(None);
                all_ok = false;
            }
        } else {
            ses.push(None);
            all_ok = false;
        }
    }
    (ses, all_ok)
}

fn make_param_estimate(value: f64, se: Option<f64>, t_crit: f64) -> ParameterEstimate {
    match se {
        Some(err) if err.is_finite() && t_crit.is_finite() => {
            let margin = t_crit * err;
            ParameterEstimate {
                value,
                std_error: Some(err),
                ci95_low: Some(value - margin),
                ci95_high: Some(value + margin),
            }
        }
        _ => ParameterEstimate {
            value,
            std_error: None,
            ci95_low: None,
            ci95_high: None,
        },
    }
}

struct FittedModelSpec<'a> {
    model: ModelName,
    num_params: usize,
    dmax_norm: f64,
    kd_norm: f64,
    n: f64,
    se_norm: &'a [Option<f64>],
    conditioned: bool,
}

fn finalize_model_result(ctx: &NormalizedContext<'_>, spec: FittedModelSpec<'_>) -> ModelFitResult {
    let model = spec.model;
    let num_params = spec.num_params;
    let dmax_norm = spec.dmax_norm;
    let kd_norm = spec.kd_norm;
    let n = spec.n;
    let se_norm = spec.se_norm;
    let conditioned = spec.conditioned;

    let concs = ctx.input.ligand_concs_um();
    let shifts = ctx.input.delta_shifts();
    let pt = ctx.input.protein_conc_um();
    let n_obs = concs.len();

    let dmax = dmax_norm * ctx.y_scale;
    let kd = kd_norm * ctx.conc_scale;
    let dof = n_obs - num_params;
    let t_crit = t_critical_95(dof);

    let se_dmax = se_norm.first().copied().flatten().map(|v| v * ctx.y_scale);
    let se_kd = se_norm
        .get(1)
        .copied()
        .flatten()
        .map(|v| v * ctx.conc_scale);
    let se_n = if num_params == 3 {
        se_norm.get(2).copied().flatten()
    } else {
        None
    };

    let dmax_est = make_param_estimate(dmax, se_dmax, t_crit);
    let kd_est = make_param_estimate(kd, se_kd, t_crit);
    let n_est = make_param_estimate(n, se_n, t_crit);

    let mut points = Vec::with_capacity(n_obs);
    let mut rss = 0.0;
    for (index, (&lt, &delta_obs)) in concs.iter().zip(shifts.iter()).enumerate() {
        let (theta, lfree) = match model {
            ModelName::SimpleHill => (hill_fraction(lt, kd, n), lt),
            ModelName::WilliamsonQuad => {
                let th = williamson_quad(lt, pt, kd, 1.0);
                let lf = (lt - pt * th).max(0.0);
                (th, lf)
            }
            ModelName::QuadHill => {
                let lf = solve_lfree(
                    lt,
                    pt,
                    kd,
                    n,
                    ctx.config.lfree_tol,
                    ctx.config.lfree_max_iter,
                );
                (hill_fraction(lf, kd, n), lf)
            }
        };

        let bound_conc = match model {
            ModelName::SimpleHill => 0.0,
            _ => pt * theta,
        };
        let depletion_pct = match model {
            ModelName::SimpleHill => 0.0,
            _ if lt > 0.0 && pt > 0.0 => ((100.0 * bound_conc) / lt).clamp(0.0, 100.0),
            _ => 0.0,
        };
        let delta_pred = dmax * theta;
        let residual = delta_obs - delta_pred;
        rss += residual * residual;

        points.push(PointDiagnostic {
            index,
            ligand_total: lt,
            delta_obs,
            delta_pred,
            residual,
            ligand_free: lfree,
            bound_conc,
            depletion_pct,
            occupancy_theta: theta,
        });
    }

    let mean_y = shifts.iter().sum::<f64>() / n_obs as f64;
    let tss: f64 = shifts.iter().map(|&y| (y - mean_y).powi(2)).sum();
    let rmse = (rss / n_obs as f64).sqrt();
    let residual_se = (rss / dof.max(1) as f64).sqrt();
    let r_squared = if tss > 0.0 {
        1.0 - rss / tss
    } else if rss == 0.0 {
        1.0
    } else {
        0.0
    };

    let eff_variance =
        (rss / n_obs as f64).max(ctx.config.aicc_variance_floor * ctx.y_scale * ctx.y_scale);
    let k_eff = num_params + 1;
    let aic = (n_obs as f64) * eff_variance.ln() + 2.0 * (k_eff as f64);
    let aicc = if n_obs > k_eff + 1 {
        let k_f = k_eff as f64;
        Some(aic + (2.0 * k_f * (k_f + 1.0)) / ((n_obs - k_eff - 1) as f64))
    } else {
        None
    };
    let bic = (n_obs as f64) * eff_variance.ln() + (k_eff as f64) * (n_obs as f64).ln();
    let pt_over_kd = if kd > 0.0 { pt / kd } else { f64::INFINITY };

    ModelFitResult {
        model,
        label: model.label().to_owned(),
        num_params,
        dmax: dmax_est,
        kd: kd_est,
        hill_n: n_est,
        rmse,
        residual_se,
        r_squared,
        rss,
        aic,
        aicc,
        bic,
        delta_aicc: None,
        dof,
        t_critical_95: t_crit,
        pt_over_kd,
        jacobian_conditioned: conditioned,
        points,
    }
}

fn fit_hill_ctx(ctx: &NormalizedContext<'_>) -> ModelFitResult {
    let kd_grid = build_kd_grid(ctx, false);
    let mut grid_candidates = Vec::with_capacity(kd_grid.len() * ctx.config.hill_n_grid.len());

    for &kd in &kd_grid {
        let log_kd = kd.ln();
        for &n in &ctx.config.hill_n_grid {
            let unit_preds: Vec<f64> = ctx
                .concs_norm
                .iter()
                .map(|&l| hill_fraction(l, kd, n))
                .collect();
            let dmax = optimal_dmax(&ctx.shifts_norm, &unit_preds, ctx.dmax_min, ctx.dmax_max);
            let rss: f64 = ctx
                .shifts_norm
                .iter()
                .zip(unit_preds.iter())
                .map(|(&y, &f)| {
                    let r = y - dmax * f;
                    r * r
                })
                .sum();
            grid_candidates.push(GridCandidate {
                dmax,
                log_kd,
                log_n: n.ln(),
                rss,
            });
        }
    }

    let starts = select_diverse_candidates(
        grid_candidates,
        ctx.config.multi_start_count,
        ctx.config.min_candidate_log_dist,
    );

    let objective = |v: &[f64]| -> f64 {
        let (dmax, log_kd, log_n) = (v[0], v[1], v[2]);
        let mut penalty = 0.0;
        if dmax < ctx.dmax_min {
            penalty += (ctx.dmax_min - dmax).powi(2) * 1e8;
        }
        if dmax > ctx.dmax_max {
            penalty += (dmax - ctx.dmax_max).powi(2) * 1e8;
        }
        if log_kd < ctx.log_kd_min {
            penalty += (ctx.log_kd_min - log_kd).powi(2) * 1e8;
        }
        if log_kd > ctx.log_kd_max {
            penalty += (log_kd - ctx.log_kd_max).powi(2) * 1e8;
        }
        if log_n < ctx.log_n_min {
            penalty += (ctx.log_n_min - log_n).powi(2) * 1e8;
        }
        if log_n > ctx.log_n_max {
            penalty += (log_n - ctx.log_n_max).powi(2) * 1e8;
        }
        if penalty > 0.0 {
            return 1e12 + penalty;
        }

        let kd = log_kd.exp();
        let n = log_n.exp();
        ctx.concs_norm
            .iter()
            .zip(ctx.shifts_norm.iter())
            .map(|(&l, &y)| {
                let r = y - dmax * hill_fraction(l, kd, n);
                r * r
            })
            .sum()
    };

    let mut best = (
        vec![starts[0].dmax, starts[0].log_kd, starts[0].log_n],
        starts[0].rss,
    );
    for s in &starts {
        let res = nelder_mead(
            &objective,
            &[s.dmax, s.log_kd, s.log_n],
            &[(0.1 * s.dmax).max(0.05), 0.25, 0.15],
            ctx.config.nelder_mead_max_iter,
            ctx.config.nelder_mead_tol,
        );
        if res.1 < best.1 {
            best = res;
        }
    }

    let clamp_vec = |v: &[f64]| -> Vec<f64> {
        vec![
            v[0].clamp(ctx.dmax_min, ctx.dmax_max),
            v[1].clamp(ctx.log_kd_min, ctx.log_kd_max),
            v[2].clamp(ctx.log_n_min, ctx.log_n_max),
        ]
    };

    let predict_vec = |v: &[f64]| -> Vec<f64> {
        let kd = v[1].exp();
        let n = v[2].exp();
        ctx.concs_norm
            .iter()
            .map(|&l| v[0] * hill_fraction(l, kd, n))
            .collect()
    };

    let polished = polish_levenberg_marquardt(
        &predict_vec,
        &ctx.shifts_norm,
        &best.0,
        &clamp_vec,
        ctx.config.lm_max_iter,
        ctx.config.lm_initial_lambda,
    );
    let dmax_norm = polished[0];
    let kd_norm = polished[1].exp();
    let n_opt = polished[2].exp();

    let predict_phys = |p: &[f64]| -> Vec<f64> {
        ctx.concs_norm
            .iter()
            .map(|&l| p[0] * hill_fraction(l, p[1], p[2]))
            .collect()
    };
    let final_preds = predict_phys(&[dmax_norm, kd_norm, n_opt]);
    let rss_norm: f64 = ctx
        .shifts_norm
        .iter()
        .zip(final_preds.iter())
        .map(|(&y, &p)| (y - p).powi(2))
        .sum();
    let (ses, conditioned) = compute_scaled_ses(
        &predict_phys,
        &[dmax_norm, kd_norm, n_opt],
        &ctx.shifts_norm,
        rss_norm,
        ctx.concs_norm.len() - 3,
        ctx.config.jacobian_rel_step,
    );

    finalize_model_result(
        ctx,
        FittedModelSpec {
            model: ModelName::SimpleHill,
            num_params: 3,
            dmax_norm,
            kd_norm,
            n: n_opt,
            se_norm: &ses,
            conditioned,
        },
    )
}

fn fit_quad_ctx(ctx: &NormalizedContext<'_>) -> ModelFitResult {
    let kd_grid = build_kd_grid(ctx, true);
    let mut grid_candidates = Vec::with_capacity(kd_grid.len());

    for &kd in &kd_grid {
        let unit_preds: Vec<f64> = ctx
            .concs_norm
            .iter()
            .map(|&lt| williamson_quad(lt, ctx.pt_norm, kd, 1.0))
            .collect();
        let dmax = optimal_dmax(&ctx.shifts_norm, &unit_preds, ctx.dmax_min, ctx.dmax_max);
        let rss: f64 = ctx
            .shifts_norm
            .iter()
            .zip(unit_preds.iter())
            .map(|(&y, &f)| {
                let r = y - dmax * f;
                r * r
            })
            .sum();
        grid_candidates.push(GridCandidate {
            dmax,
            log_kd: kd.ln(),
            log_n: 0.0,
            rss,
        });
    }

    let starts = select_diverse_candidates(
        grid_candidates,
        ctx.config.multi_start_count.min(6),
        ctx.config.min_candidate_log_dist,
    );

    let objective = |v: &[f64]| -> f64 {
        let (dmax, log_kd) = (v[0], v[1]);
        let mut penalty = 0.0;
        if dmax < ctx.dmax_min {
            penalty += (ctx.dmax_min - dmax).powi(2) * 1e8;
        }
        if dmax > ctx.dmax_max {
            penalty += (dmax - ctx.dmax_max).powi(2) * 1e8;
        }
        if log_kd < ctx.log_kd_min {
            penalty += (ctx.log_kd_min - log_kd).powi(2) * 1e8;
        }
        if log_kd > ctx.log_kd_max {
            penalty += (log_kd - ctx.log_kd_max).powi(2) * 1e8;
        }
        if penalty > 0.0 {
            return 1e12 + penalty;
        }

        let kd = log_kd.exp();
        ctx.concs_norm
            .iter()
            .zip(ctx.shifts_norm.iter())
            .map(|(&lt, &y)| {
                let r = y - williamson_quad(lt, ctx.pt_norm, kd, dmax);
                r * r
            })
            .sum()
    };

    let mut best = (vec![starts[0].dmax, starts[0].log_kd], starts[0].rss);
    for s in &starts {
        let res = nelder_mead(
            &objective,
            &[s.dmax, s.log_kd],
            &[(0.1 * s.dmax).max(0.05), 0.25],
            ctx.config.nelder_mead_max_iter,
            ctx.config.nelder_mead_tol,
        );
        if res.1 < best.1 {
            best = res;
        }
    }

    let clamp_vec = |v: &[f64]| -> Vec<f64> {
        vec![
            v[0].clamp(ctx.dmax_min, ctx.dmax_max),
            v[1].clamp(ctx.log_kd_min, ctx.log_kd_max),
        ]
    };

    let predict_vec = |v: &[f64]| -> Vec<f64> {
        let kd = v[1].exp();
        ctx.concs_norm
            .iter()
            .map(|&lt| williamson_quad(lt, ctx.pt_norm, kd, v[0]))
            .collect()
    };

    let polished = polish_levenberg_marquardt(
        &predict_vec,
        &ctx.shifts_norm,
        &best.0,
        &clamp_vec,
        ctx.config.lm_max_iter,
        ctx.config.lm_initial_lambda,
    );
    let dmax_norm = polished[0];
    let kd_norm = polished[1].exp();

    let predict_phys = |p: &[f64]| -> Vec<f64> {
        ctx.concs_norm
            .iter()
            .map(|&lt| williamson_quad(lt, ctx.pt_norm, p[1], p[0]))
            .collect()
    };
    let final_preds = predict_phys(&[dmax_norm, kd_norm]);
    let rss_norm: f64 = ctx
        .shifts_norm
        .iter()
        .zip(final_preds.iter())
        .map(|(&y, &p)| (y - p).powi(2))
        .sum();
    let (ses, conditioned) = compute_scaled_ses(
        &predict_phys,
        &[dmax_norm, kd_norm],
        &ctx.shifts_norm,
        rss_norm,
        ctx.concs_norm.len() - 2,
        ctx.config.jacobian_rel_step,
    );

    finalize_model_result(
        ctx,
        FittedModelSpec {
            model: ModelName::WilliamsonQuad,
            num_params: 2,
            dmax_norm,
            kd_norm,
            n: 1.0,
            se_norm: &ses,
            conditioned,
        },
    )
}

fn fit_quad_hill_ctx(
    ctx: &NormalizedContext<'_>,
    quad_seed: Option<&ModelFitResult>,
) -> ModelFitResult {
    let kd_grid = build_kd_grid(ctx, true);
    let mut grid_candidates = Vec::with_capacity(kd_grid.len() * ctx.config.hill_n_grid.len());

    for &kd in &kd_grid {
        let log_kd = kd.ln();
        for &n in &ctx.config.hill_n_grid {
            let unit_preds: Vec<f64> = ctx
                .concs_norm
                .iter()
                .map(|&lt| {
                    quad_hill_predict(
                        lt,
                        ctx.pt_norm,
                        kd,
                        n,
                        1.0,
                        ctx.config.lfree_tol,
                        ctx.config.lfree_max_iter,
                    )
                })
                .collect();
            let dmax = optimal_dmax(&ctx.shifts_norm, &unit_preds, ctx.dmax_min, ctx.dmax_max);
            let rss: f64 = ctx
                .shifts_norm
                .iter()
                .zip(unit_preds.iter())
                .map(|(&y, &f)| {
                    let r = y - dmax * f;
                    r * r
                })
                .sum();
            grid_candidates.push(GridCandidate {
                dmax,
                log_kd,
                log_n: n.ln(),
                rss,
            });
        }
    }

    let mut starts = select_diverse_candidates(
        grid_candidates,
        ctx.config.multi_start_count.saturating_sub(1).max(1),
        ctx.config.min_candidate_log_dist,
    );

    if let Some(q) = quad_seed {
        let seed_dmax = (q.dmax.value / ctx.y_scale).clamp(ctx.dmax_min, ctx.dmax_max);
        let seed_log_kd = (q.kd.value / ctx.conc_scale)
            .ln()
            .clamp(ctx.log_kd_min, ctx.log_kd_max);
        let seed_kd = seed_log_kd.exp();
        let seed_rss: f64 = ctx
            .concs_norm
            .iter()
            .zip(ctx.shifts_norm.iter())
            .map(|(&lt, &y)| {
                let p = quad_hill_predict(
                    lt,
                    ctx.pt_norm,
                    seed_kd,
                    1.0,
                    seed_dmax,
                    ctx.config.lfree_tol,
                    ctx.config.lfree_max_iter,
                );
                (y - p).powi(2)
            })
            .sum();
        starts.insert(
            0,
            GridCandidate {
                dmax: seed_dmax,
                log_kd: seed_log_kd,
                log_n: 0.0,
                rss: seed_rss,
            },
        );
    }

    let objective = |v: &[f64]| -> f64 {
        let (dmax, log_kd, log_n) = (v[0], v[1], v[2]);
        let mut penalty = 0.0;
        if dmax < ctx.dmax_min {
            penalty += (ctx.dmax_min - dmax).powi(2) * 1e8;
        }
        if dmax > ctx.dmax_max {
            penalty += (dmax - ctx.dmax_max).powi(2) * 1e8;
        }
        if log_kd < ctx.log_kd_min {
            penalty += (ctx.log_kd_min - log_kd).powi(2) * 1e8;
        }
        if log_kd > ctx.log_kd_max {
            penalty += (log_kd - ctx.log_kd_max).powi(2) * 1e8;
        }
        if log_n < ctx.log_n_min {
            penalty += (ctx.log_n_min - log_n).powi(2) * 1e8;
        }
        if log_n > ctx.log_n_max {
            penalty += (log_n - ctx.log_n_max).powi(2) * 1e8;
        }
        if penalty > 0.0 {
            return 1e12 + penalty;
        }

        let kd = log_kd.exp();
        let n = log_n.exp();
        ctx.concs_norm
            .iter()
            .zip(ctx.shifts_norm.iter())
            .map(|(&lt, &y)| {
                let p = quad_hill_predict(
                    lt,
                    ctx.pt_norm,
                    kd,
                    n,
                    dmax,
                    ctx.config.lfree_tol,
                    ctx.config.lfree_max_iter,
                );
                (y - p).powi(2)
            })
            .sum()
    };

    let mut best = (
        vec![starts[0].dmax, starts[0].log_kd, starts[0].log_n],
        starts[0].rss,
    );
    for s in &starts {
        let res = nelder_mead(
            &objective,
            &[s.dmax, s.log_kd, s.log_n],
            &[(0.1 * s.dmax).max(0.05), 0.25, 0.15],
            ctx.config.nelder_mead_max_iter,
            ctx.config.nelder_mead_tol,
        );
        if res.1 < best.1 {
            best = res;
        }
    }

    let clamp_vec = |v: &[f64]| -> Vec<f64> {
        vec![
            v[0].clamp(ctx.dmax_min, ctx.dmax_max),
            v[1].clamp(ctx.log_kd_min, ctx.log_kd_max),
            v[2].clamp(ctx.log_n_min, ctx.log_n_max),
        ]
    };

    let predict_vec = |v: &[f64]| -> Vec<f64> {
        let kd = v[1].exp();
        let n = v[2].exp();
        ctx.concs_norm
            .iter()
            .map(|&lt| {
                quad_hill_predict(
                    lt,
                    ctx.pt_norm,
                    kd,
                    n,
                    v[0],
                    ctx.config.lfree_tol,
                    ctx.config.lfree_max_iter,
                )
            })
            .collect()
    };

    let polished = polish_levenberg_marquardt(
        &predict_vec,
        &ctx.shifts_norm,
        &best.0,
        &clamp_vec,
        ctx.config.lm_max_iter,
        ctx.config.lm_initial_lambda,
    );
    let dmax_norm = polished[0];
    let kd_norm = polished[1].exp();
    let n_opt = polished[2].exp();

    let predict_phys = |p: &[f64]| -> Vec<f64> {
        ctx.concs_norm
            .iter()
            .map(|&lt| {
                quad_hill_predict(
                    lt,
                    ctx.pt_norm,
                    p[1],
                    p[2],
                    p[0],
                    ctx.config.lfree_tol,
                    ctx.config.lfree_max_iter,
                )
            })
            .collect()
    };
    let final_preds = predict_phys(&[dmax_norm, kd_norm, n_opt]);
    let rss_norm: f64 = ctx
        .shifts_norm
        .iter()
        .zip(final_preds.iter())
        .map(|(&y, &p)| (y - p).powi(2))
        .sum();
    let (ses, conditioned) = compute_scaled_ses(
        &predict_phys,
        &[dmax_norm, kd_norm, n_opt],
        &ctx.shifts_norm,
        rss_norm,
        ctx.concs_norm.len() - 3,
        ctx.config.jacobian_rel_step,
    );

    finalize_model_result(
        ctx,
        FittedModelSpec {
            model: ModelName::QuadHill,
            num_params: 3,
            dmax_norm,
            kd_norm,
            n: n_opt,
            se_norm: &ses,
            conditioned,
        },
    )
}

pub fn interpret_fit(
    hill: &ModelFitResult,
    quad: &ModelFitResult,
    quad_hill: &ModelFitResult,
    min_pos_conc: f64,
    protein_conc: f64,
    unit: &str,
    config: &FitConfig,
) -> DiagnosticSummary {
    let n_corr = quad_hill.hill_n.value;
    let n_app = hill.hill_n.value;
    let pt_over_kd = quad_hill.pt_over_kd;
    let l_min_label = format!("{} {unit}", format_significant(min_pos_conc, 4));
    let pt_label = format!("{} {unit}", format_significant(protein_conc, 4));

    let coverage_note = if min_pos_conc > protein_conc {
        format!(
            "Lowest nonzero titration concentration [L]_min = {l_min_label} exceeds [P]_t = {pt_label}, leaving sub-stoichiometric points ([L]_t < [P]_t) unsampled."
        )
    } else {
        format!(
            "Titration extends down to [L]_min = {l_min_label} (<= [P]_t = {pt_label}), sampling the stoichiometric depletion transition."
        )
    };

    let depletion_regime = if pt_over_kd >= 1.0 {
        "strong depletion regime"
    } else if pt_over_kd >= 0.2 {
        "moderate depletion regime"
    } else {
        "weak depletion regime"
    };
    let depletion_note = format!("[P]_t / K_d = {pt_over_kd:.2} ({depletion_regime}).");

    let delta_aicc_quad_vs_quad_hill = match (quad.aicc, quad_hill.aicc) {
        (Some(qa), Some(qha)) => Some(qa - qha),
        _ => None,
    };

    let model_note = match delta_aicc_quad_vs_quad_hill {
        Some(diff) if diff < 0.0 => format!(
            "AICc favors 1:1 tight-binding quadratic (Morrison / Williamson, n = 1) over Quad + Hill by {:.2} units.",
            diff.abs()
        ),
        Some(diff) => format!(
            "Quad + Hill improves AICc over 1:1 tight-binding quadratic (n = 1) by {diff:.2} units."
        ),
        None => String::new(),
    };

    let (severity, tier, badge, headline, summary) = if n_corr <= config.tier_clean_max {
        if n_app >= 1.35 && pt_over_kd >= 1.0 {
            (
                DiagnosticSeverity::Clean,
                "rescued-1to1".to_owned(),
                format!("True 1:1 Hit — Rescued (n <= {:.2})", config.tier_clean_max),
                "Apparent steepness is ligand depletion — potent true 1:1 binder".to_owned(),
                format!(
                    "Simple Hill n_app = {n_app:.2} drops to depletion-corrected n_corr = {n_corr:.2} after exact 1:1 tight-binding correction ([P]_t / K_d = {pt_over_kd:.2}, {depletion_regime}). \
                     Do not discard as a false-negative aggregator artifact — apparent steepness arises from stoichiometric ligand depletion on a genuinely potent 1:1 binder. \
                     {coverage_note} {model_note}"
                ),
            )
        } else {
            (
                DiagnosticSeverity::Clean,
                "clean-1to1".to_owned(),
                format!("Clean 1:1 Binding (n <= {:.2})", config.tier_clean_max),
                "Consistent with 1:1 mass-action binding".to_owned(),
                format!(
                    "Depletion-corrected Hill n = {n_corr:.2} (vs uncorrected Simple Hill n = {n_app:.2}), consistent with 1:1 mass-action binding. \
                     {depletion_note} {coverage_note} {model_note}"
                ),
            )
        }
    } else if n_corr <= config.tier_mild_max {
        (
            DiagnosticSeverity::Mild,
            "mild-steepness".to_owned(),
            format!(
                "Mild Steepness ({:.2} < n <= {:.2})",
                config.tier_clean_max, config.tier_mild_max
            ),
            "Mild residual Hill steepness persists beyond 1:1 tight-binding quadratic (Morrison / Williamson)"
                .to_owned(),
            format!(
                "Depletion-corrected Hill n = {n_corr:.2} (uncorrected Simple Hill n = {n_app:.2}). \
                 Slight positive deviation remains beyond the 1:1 tight-binding quadratic (Morrison / Williamson) near and above [L]_min = {l_min_label}; verify target [P]_t accuracy, serial dilution steps, and residuals. \
                 {depletion_note} {coverage_note} {model_note}"
            ),
        )
    } else if n_corr <= config.tier_caution_max {
        (
            DiagnosticSeverity::Caution,
            "caution-steepness".to_owned(),
            format!(
                "Caution ({:.2} < n <= {:.2})",
                config.tier_mild_max, config.tier_caution_max
            ),
            "Moderate residual steepness beyond 1:1 tight-binding quadratic (Morrison / Williamson) — caution"
                .to_owned(),
            format!(
                "Depletion-corrected Hill n = {n_corr:.2} (uncorrected Simple Hill n = {n_app:.2}). \
                 Residual steepness persists above [L]_min = {l_min_label} even after fitting the 1:1 tight-binding quadratic (Morrison / Williamson) at [P]_t = {pt_label}; \
                 check compound solubility, assay interference, stock concentration accuracy, or secondary binding sites. \
                 {depletion_note} {model_note}"
            ),
        )
    } else {
        (
            DiagnosticSeverity::Risk,
            "aggregation-risk".to_owned(),
            format!(
                "Likely False Positive / Aggregator (n > {:.2})",
                config.tier_caution_max
            ),
            "Steep Hill slope persists after depletion correction — aggregation or cooperative artifact"
                .to_owned(),
            format!(
                "Depletion-corrected Hill n = {n_corr:.2} remains > {:.2} (uncorrected Simple Hill n = {n_app:.2}). \
                 Unlike stoichiometric ligand depletion on a potent 1:1 binder, steepness persists after exact tight-binding correction — indicating likely colloidal aggregation, assay interference, nonspecific binding, or positive cooperativity. \
                 Follow up with detergent sensitivity, orthogonal binding confirmation, or lower [P]_t and points below [L]_min = {l_min_label}. \
                 {depletion_note} {model_note}",
                config.tier_caution_max
            ),
        )
    };

    DiagnosticSummary {
        severity,
        tier,
        badge,
        headline,
        summary: summary.trim().to_owned(),
        n_corrected: n_corr,
        n_apparent: n_app,
        pt_over_kd,
        min_pos_conc,
        protein_conc,
        unit: unit.to_owned(),
        delta_aicc_quad_vs_quad_hill,
    }
}

pub fn fit_hill(
    input: &TitrationInput,
    config: &FitConfig,
) -> Result<ModelFitResult, ValidationError> {
    let ctx = NormalizedContext::new(input, config)?;
    Ok(fit_hill_ctx(&ctx))
}

pub fn fit_quad(
    input: &TitrationInput,
    config: &FitConfig,
) -> Result<ModelFitResult, ValidationError> {
    let ctx = NormalizedContext::new(input, config)?;
    Ok(fit_quad_ctx(&ctx))
}

pub fn fit_quad_hill(
    input: &TitrationInput,
    config: &FitConfig,
) -> Result<ModelFitResult, ValidationError> {
    let ctx = NormalizedContext::new(input, config)?;
    let quad_seed = fit_quad_ctx(&ctx);
    Ok(fit_quad_hill_ctx(&ctx, Some(&quad_seed)))
}

pub fn fit_all_models(
    input: &TitrationInput,
    config: &FitConfig,
) -> Result<FitReport, ValidationError> {
    let ctx = NormalizedContext::new(input, config)?;
    let mut hill = fit_hill_ctx(&ctx);
    let mut quad = fit_quad_ctx(&ctx);
    let mut quad_hill = fit_quad_hill_ctx(&ctx, Some(&quad));

    let candidates = [
        (ModelName::SimpleHill, hill.aicc, hill.aic),
        (ModelName::WilliamsonQuad, quad.aicc, quad.aic),
        (ModelName::QuadHill, quad_hill.aicc, quad_hill.aic),
    ];

    let finite_aicc_min = candidates
        .iter()
        .filter_map(|&(_, aicc, _)| aicc)
        .reduce(f64::min);

    let best_model = if let Some(min_aicc) = finite_aicc_min {
        hill.delta_aicc = hill.aicc.map(|v| v - min_aicc);
        quad.delta_aicc = quad.aicc.map(|v| v - min_aicc);
        quad_hill.delta_aicc = quad_hill.aicc.map(|v| v - min_aicc);
        candidates
            .iter()
            .filter_map(|&(m, aicc, _)| aicc.map(|v| (m, v)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(m, _)| m)
            .unwrap_or(ModelName::QuadHill)
    } else {
        candidates
            .iter()
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(m, _, _)| *m)
            .unwrap_or(ModelName::QuadHill)
    };

    let max_depletion_pct = quad_hill
        .points
        .iter()
        .map(|p| p.depletion_pct)
        .fold(0.0_f64, f64::max);

    let diagnostic = interpret_fit(
        &hill,
        &quad,
        &quad_hill,
        ctx.min_pos_conc,
        input.protein_conc_um(),
        input.unit(),
        config,
    );

    Ok(FitReport {
        schema_version: SCHEMA_VERSION.to_owned(),
        unit: input.unit().to_owned(),
        protein_conc: input.protein_conc_um(),
        n_points: input.ligand_concs_um().len(),
        min_pos_conc: ctx.min_pos_conc,
        max_conc: ctx.max_conc,
        has_zero_point: ctx.has_zero_point,
        is_sorted: ctx.is_sorted,
        max_depletion_pct,
        best_model,
        simple_hill: hill,
        williamson_quad: quad,
        quad_hill,
        diagnostic,
    })
}

fn sample_single_on_grid(
    report: &FitReport,
    config: &FitConfig,
    max_x: f64,
    log_min: f64,
    log_max: f64,
) -> CurveSamples {
    let n_samples = config.curve_sample_points;
    let pt = report.protein_conc;

    let eval_at = |lt: f64| -> CurvePoint {
        CurvePoint {
            ligand_total: lt,
            simple_hill: simple_hill(
                lt,
                report.simple_hill.kd.value,
                report.simple_hill.hill_n.value,
                report.simple_hill.dmax.value,
            ),
            williamson_quad: williamson_quad(
                lt,
                pt,
                report.williamson_quad.kd.value,
                report.williamson_quad.dmax.value,
            ),
            quad_hill: quad_hill_predict(
                lt,
                pt,
                report.quad_hill.kd.value,
                report.quad_hill.hill_n.value,
                report.quad_hill.dmax.value,
                config.lfree_tol,
                config.lfree_max_iter,
            ),
        }
    };

    let mut linear = Vec::with_capacity(n_samples);
    for i in 0..n_samples {
        let t = i as f64 / (n_samples - 1) as f64;
        linear.push(eval_at(t * max_x));
    }

    let mut log_x = Vec::with_capacity(n_samples);
    let ln_lo = log_min.ln();
    let ln_hi = log_max.ln();
    for i in 0..n_samples {
        let t = i as f64 / (n_samples - 1) as f64;
        log_x.push(eval_at((ln_lo + t * (ln_hi - ln_lo)).exp()));
    }

    CurveSamples { linear, log_x }
}

pub fn sample_curves(
    report: &FitReport,
    config: &FitConfig,
) -> Result<CurveSamples, ValidationError> {
    config.validate()?;
    let max_x = (report.max_conc * 1.05).max(report.min_pos_conc * 1.1);
    let log_min = (report.min_pos_conc * 0.45).max(1e-12);
    let log_max = (report.max_conc * 1.2).max(log_min * 10.0);
    Ok(sample_single_on_grid(
        report, config, max_x, log_min, log_max,
    ))
}

pub fn fit_comparison(
    input: &ComparisonInput,
    config: &FitConfig,
) -> Result<ComparisonReport, ValidationError> {
    config.validate()?;
    if input.curves.is_empty() || input.curves.len() > 2 {
        return Err(ValidationError::new(format!(
            "ComparisonInput requires 1 or 2 curves, got {}.",
            input.curves.len()
        )));
    }

    let mut fitted = Vec::with_capacity(input.curves.len());
    for (pos, curve) in input.curves.iter().enumerate() {
        let expected = pos + 1;
        if curve.index != expected {
            return Err(ValidationError::new(format!(
                "ComparisonInput curve indices must be consecutive 1..={}, expected {} but got {}.",
                input.curves.len(),
                expected,
                curve.index
            )));
        }
        let report = fit_all_models(&curve.input, config)?;
        fitted.push(IndexedFitReport {
            index: curve.index,
            label: curve.label.clone(),
            report,
        });
    }

    let comparison = if fitted.len() == 2 {
        let r1 = &fitted[0].report;
        let r2 = &fitted[1].report;
        let kd1 = r1.quad_hill.kd.value;
        let kd2 = r2.quad_hill.kd.value;
        let kd_ratio_2_over_1 = if kd1 > 0.0 && kd2.is_finite() {
            kd2 / kd1
        } else {
            0.0
        };
        Some(ComparisonMetrics {
            kd_ratio_2_over_1,
            delta_kd: kd2 - kd1,
            delta_hill_n: r2.quad_hill.hill_n.value - r1.quad_hill.hill_n.value,
            delta_dmax: r2.quad_hill.dmax.value - r1.quad_hill.dmax.value,
            same_unit: r1.unit == r2.unit,
            unit_1: r1.unit.clone(),
            unit_2: r2.unit.clone(),
        })
    } else {
        None
    };

    Ok(ComparisonReport {
        schema_version: SCHEMA_VERSION.to_owned(),
        curves: fitted,
        comparison,
    })
}

pub fn sample_comparison_curves(
    report: &ComparisonReport,
    config: &FitConfig,
) -> Result<ComparisonCurveSamples, ValidationError> {
    config.validate()?;
    if report.curves.is_empty() {
        return Err(ValidationError::new(
            "ComparisonReport must contain at least one curve.",
        ));
    }

    let min_pos_conc = report
        .curves
        .iter()
        .map(|c| c.report.min_pos_conc)
        .fold(f64::INFINITY, f64::min);
    let max_conc = report
        .curves
        .iter()
        .map(|c| c.report.max_conc)
        .fold(0.0_f64, f64::max);
    let has_zero_point = report.curves.iter().any(|c| c.report.has_zero_point);

    let max_x = (max_conc * 1.05).max(min_pos_conc * 1.1);
    let log_min = (min_pos_conc * 0.45).max(1e-12);
    let log_max = (max_conc * 1.2).max(log_min * 10.0);

    let curves = report
        .curves
        .iter()
        .map(|c| IndexedCurveSamples {
            index: c.index,
            label: c.label.clone(),
            samples: sample_single_on_grid(&c.report, config, max_x, log_min, log_max),
        })
        .collect();

    Ok(ComparisonCurveSamples {
        max_conc,
        min_pos_conc,
        has_zero_point,
        curves,
    })
}
