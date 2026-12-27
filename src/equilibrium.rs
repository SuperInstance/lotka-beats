use serde::{Deserialize, Serialize};

use crate::dynamics::LotkaVolterra;
use crate::ecosystem::MusicEcosystem;
use crate::error::Error;

/// Stability classification of a fixed point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stability {
    /// All eigenvalues have negative real parts.
    Stable,
    /// At least one eigenvalue has positive real part.
    Unstable,
    /// Mixed positive and negative eigenvalues.
    Saddle,
    /// Eigenvalues are purely imaginary or zero.
    Neutral,
    /// Not known: the inputs are not finite or the iteration did not settle.
    Unknown,
}

/// A fixed point (equilibrium genre) of the ecosystem.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EquilibriumGenre {
    /// Population values at the fixed point.
    pub populations: Vec<f64>,
    /// Stability classification.
    pub stability: Stability,
    /// Auto-generated name for a new fusion genre.
    pub name: Option<String>,
}

/// Find the trivial fixed point (all populations zero).
pub fn trivial_fixed_point(n: usize) -> Vec<f64> {
    vec![0.0; n]
}

/// Find non-trivial fixed points by solving the nullcline equations.
///
/// For dN_i/dt = 0 with N_i ≠ 0:
///   r_i + Σ_j a_ij * N_j = 0
///
/// This is a linear system: A * N = -r
pub fn find_fixed_points(ecosystem: &MusicEcosystem) -> Result<Vec<EquilibriumGenre>, Error> {
    if ecosystem.species.is_empty() {
        return Err(Error::EmptyEcosystem);
    }

    let solver = LotkaVolterra::from_species(&ecosystem.species)?;
    let n = ecosystem.species.len();
    let matrix = solver.interaction_matrix();
    let intrinsic = solver.intrinsic_rates();

    let mut results = Vec::new();

    // Trivial equilibrium
    let trivial = trivial_fixed_point(n);
    results.push(EquilibriumGenre {
        populations: trivial,
        stability: analyze_stability(matrix, intrinsic, &vec![0.0; n], n),
        name: Some("Silence".to_string()),
    });

    // Non-trivial: solve A * N* = -r via Gaussian elimination
    if let Some(mut fp) = solve_linear_system(matrix, intrinsic, n) {
        // Clamp small negatives to zero
        for val in &mut fp {
            if *val < 0.0 && *val > -1e-10 {
                *val = 0.0;
            }
        }
        let valid = fp.iter().all(|&v| v >= 0.0);
        if valid {
            let stability = analyze_stability(matrix, intrinsic, &fp, n);
            let name = generate_genre_name(&ecosystem.species, &fp);
            results.push(EquilibriumGenre {
                populations: fp,
                stability,
                name: Some(name),
            });
        }
    }

    Ok(results)
}

/// Gaussian elimination to solve A * x = -r.
#[allow(clippy::needless_range_loop)]
fn solve_linear_system(a: &[Vec<f64>], r: &[f64], n: usize) -> Option<Vec<f64>> {
    // Augmented matrix [A | -r]
    let mut aug = vec![vec![0.0; n + 1]; n];
    for i in 0..n {
        for j in 0..n {
            aug[i][j] = a[i][j];
        }
        aug[i][n] = -r[i];
    }

    // Forward elimination with partial pivoting
    for col in 0..n {
        // Find pivot
        let mut max_row = col;
        let mut max_val = aug[col][col].abs();
        for row in (col + 1)..n {
            if aug[row][col].abs() > max_val {
                max_val = aug[row][col].abs();
                max_row = row;
            }
        }
        if max_val < 1e-12 {
            return None; // Singular
        }
        aug.swap(col, max_row);

        let pivot = aug[col][col];
        for row in (col + 1)..n {
            let factor = aug[row][col] / pivot;
            for j in col..=n {
                aug[row][j] -= factor * aug[col][j];
            }
        }
    }

    // Back substitution
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        if aug[i][i].abs() < 1e-12 {
            return None;
        }
        x[i] = aug[i][n];
        for j in (i + 1)..n {
            x[i] -= aug[i][j] * x[j];
        }
        x[i] /= aug[i][i];
    }
    Some(x)
}

fn analyze_stability(a: &[Vec<f64>], r: &[f64], fp: &[f64], n: usize) -> Stability {
    // J_ij = x_i a_ij, plus the per-capita growth of i on the diagonal. That
    // term is zero where x_i > 0 at a fixed point, and matters where x_i = 0.
    let mut jac = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..n {
            jac[i][j] = a[i][j] * fp[i];
        }
        if fp[i] == 0.0 {
            jac[i][i] += r[i] + a[i].iter().zip(fp).map(|(c, x)| c * x).sum::<f64>();
        }
    }
    let size = jac.iter().flatten().fold(0.0_f64, |m, v| m.max(v.abs()));
    let Some(real_parts) = eigenvalue_real_parts(jac) else {
        return Stability::Unknown;
    };
    let tol = 1e-10 * size;
    let has_positive = real_parts.iter().any(|&re| re > tol);
    let has_negative = real_parts.iter().any(|&re| re < -tol);

    if has_positive && has_negative {
        Stability::Saddle
    } else if has_positive {
        Stability::Unstable
    } else if real_parts.iter().all(|&re| re < -tol) {
        Stability::Stable
    } else {
        Stability::Neutral
    }
}

/// A complex number as (real, imaginary).
type C = (f64, f64);

fn add(a: C, b: C) -> C {
    (a.0 + b.0, a.1 + b.1)
}
fn sub(a: C, b: C) -> C {
    (a.0 - b.0, a.1 - b.1)
}
fn mul(a: C, b: C) -> C {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}
fn conj(a: C) -> C {
    (a.0, -a.1)
}
fn abs(a: C) -> f64 {
    a.0.hypot(a.1)
}
fn sqrt(a: C) -> C {
    let m = abs(a);
    let re = ((m + a.0) / 2.0).max(0.0).sqrt();
    let im = ((m - a.0) / 2.0).max(0.0).sqrt();
    (re, if a.1 < 0.0 { -im } else { im })
}

/// Real parts of all eigenvalues: Hessenberg reduction, then shifted QR.
/// `None` if the matrix is not finite or the iteration does not converge.
// Row and column operations read best with indices.
#[allow(clippy::needless_range_loop)]
fn eigenvalue_real_parts(mut a: Vec<Vec<f64>>) -> Option<Vec<f64>> {
    let n = a.len();
    if a.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    for k in 1..n.saturating_sub(1) {
        let pivot = (k..n).max_by(|&i, &j| a[i][k - 1].abs().total_cmp(&a[j][k - 1].abs()))?;
        if a[pivot][k - 1] == 0.0 {
            continue;
        }
        a.swap(pivot, k);
        for row in a.iter_mut() {
            row.swap(pivot, k);
        }
        for i in k + 1..n {
            let f = a[i][k - 1] / a[k][k - 1];
            for j in 0..n {
                a[i][j] -= f * a[k][j];
            }
            for row in a.iter_mut() {
                row[k] += f * row[i];
            }
        }
    }
    let size = a.iter().flatten().fold(0.0_f64, |m, v| m.max(v.abs()));
    let mut h: Vec<Vec<C>> = a
        .iter()
        .map(|r| r.iter().map(|&v| (v, 0.0)).collect())
        .collect();
    let mut out = Vec::with_capacity(n);
    let mut m = n;
    let mut iter = 0;
    while m > 0 {
        if m == 1 {
            out.push(h[0][0].0);
            break;
        }
        let near = abs(h[m - 1][m - 1]) + abs(h[m - 2][m - 2]);
        let negligible = f64::EPSILON * if near > 0.0 { near } else { size };
        if abs(h[m - 1][m - 2]) <= negligible {
            out.push(h[m - 1][m - 1].0);
            m -= 1;
            iter = 0;
            continue;
        }
        iter += 1;
        if iter > 100 {
            return None;
        }
        // Wilkinson shift from the trailing 2x2, with an occasional kick.
        let (p, q, r, s) = (
            h[m - 2][m - 2],
            h[m - 2][m - 1],
            h[m - 1][m - 2],
            h[m - 1][m - 1],
        );
        let half = mul(sub(p, s), (0.5, 0.0));
        let root = sqrt(add(mul(half, half), mul(q, r)));
        let mean = mul(add(p, s), (0.5, 0.0));
        let (e1, e2) = (add(mean, root), sub(mean, root));
        let mut shift = if abs(sub(e1, s)) < abs(sub(e2, s)) {
            e1
        } else {
            e2
        };
        if iter % 10 == 0 {
            shift = add(s, (abs(r), abs(r)));
        }
        for (i, row) in h.iter_mut().enumerate().take(m) {
            row[i] = sub(row[i], shift);
        }
        let mut rotations = Vec::with_capacity(m - 1);
        for k in 0..m - 1 {
            let (x, y) = (h[k][k], h[k + 1][k]);
            let norm = abs(x).hypot(abs(y));
            let (c, s) = if norm == 0.0 {
                ((1.0, 0.0), (0.0, 0.0))
            } else {
                ((x.0 / norm, x.1 / norm), (y.0 / norm, y.1 / norm))
            };
            for j in k..m {
                let (u, v) = (h[k][j], h[k + 1][j]);
                h[k][j] = add(mul(conj(c), u), mul(conj(s), v));
                h[k + 1][j] = sub(mul(c, v), mul(s, u));
            }
            rotations.push((c, s));
        }
        for (k, &(c, s)) in rotations.iter().enumerate() {
            for row in h.iter_mut().take(k + 2) {
                let (u, v) = (row[k], row[k + 1]);
                row[k] = add(mul(u, c), mul(v, s));
                row[k + 1] = sub(mul(v, conj(c)), mul(u, conj(s)));
            }
        }
        for (i, row) in h.iter_mut().enumerate().take(m) {
            row[i] = add(row[i], shift);
        }
    }
    Some(out)
}

/// Auto-generate a genre name from the equilibrium population distribution.
fn generate_genre_name(species: &[crate::species::MusicalSpecies], fp: &[f64]) -> String {
    let total: f64 = fp.iter().sum();
    if total <= 0.0 {
        return "Void".to_string();
    }

    // Get the top contributing species
    let mut indexed: Vec<(usize, f64)> = fp.iter().copied().enumerate().collect();
    indexed.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    let top = &indexed[0];
    if top.1 / total > 0.8 {
        format!("Pure {} Fusion", species[top.0].name)
    } else if indexed.len() >= 2 && indexed[1].1 / total > 0.2 {
        format!(
            "{}-{} Crossover",
            species[indexed[0].0].name, species[indexed[1].0].name
        )
    } else {
        format!("{}-dominated Equilibrium", species[indexed[0].0].name)
    }
}
