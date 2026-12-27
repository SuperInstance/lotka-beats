#![allow(clippy::needless_range_loop)]
use lotka_beats::equilibrium::find_fixed_points;
use lotka_beats::midi::{ecosystem_to_midi, population_to_chord};
use lotka_beats::*;

/// An ecosystem whose Jacobian at the all-ones fixed point is `m`.
fn eco(m: &[Vec<f64>]) -> MusicEcosystem {
    let mut e = MusicEcosystem::new(0.01).unwrap();
    for (i, row) in m.iter().enumerate() {
        let r: f64 = -row.iter().sum::<f64>();
        e.add_species(
            MusicalSpecies::new(format!("s{i}"), 1.0)
                .growth_rate(r)
                .death_rate(0.0)
                .interaction(row.clone()),
        );
    }
    e
}

fn coexistence(m: &[Vec<f64>]) -> Stability {
    let points = find_fixed_points(&eco(m)).unwrap();
    points[1].stability
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
        (self.0 >> 40) as f64 / (1u64 << 24) as f64 * 2.0 - 1.0
    }
}

#[test]
fn three_species_agree_with_routh_hurwitz() {
    let mut rng = Rng(7);
    for _ in 0..500 {
        let m: Vec<Vec<f64>> = (0..3)
            .map(|_| (0..3).map(|_| rng.next()).collect())
            .collect();
        let d2 = |i: usize, j: usize| m[i][i] * m[j][j] - m[i][j] * m[j][i];
        let a1 = -(m[0][0] + m[1][1] + m[2][2]);
        let a2 = d2(0, 1) + d2(0, 2) + d2(1, 2);
        let a3 = -(m[0][0] * d2(1, 2) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]));
        let margin = a1.abs().min(a3.abs()).min((a1 * a2 - a3).abs());
        if margin < 1e-3 {
            continue;
        }
        let stable = a1 > 0.0 && a3 > 0.0 && a1 * a2 > a3;
        assert_eq!(coexistence(&m) == Stability::Stable, stable, "{m:?}");
    }
}

#[test]
fn known_spectra_up_to_six_species() {
    let mut rng = Rng(11);
    for n in 3..=6 {
        for case in 0..60 {
            // P * D * P^-1 has the eigenvalues on the diagonal of D.
            let mut m: Vec<Vec<f64>> = vec![vec![0.0; n]; n];
            for (i, row) in m.iter_mut().enumerate() {
                row[i] = -0.2 - (i as f64) * 0.3 - rng.next().abs() * 0.1;
            }
            let want = match case % 3 {
                0 => Stability::Stable,
                1 => {
                    m[0][0] = 0.7;
                    Stability::Saddle
                }
                _ => {
                    for (i, row) in m.iter_mut().enumerate() {
                        row[i] = -row[i];
                    }
                    Stability::Unstable
                }
            };
            for _ in 0..8 {
                let i = (rng.next().abs() * n as f64) as usize % n;
                let j = (i + 1 + (rng.next().abs() * (n - 1) as f64) as usize % (n - 1)) % n;
                let k = rng.next();
                // Similarity by an elementary matrix.
                for c in 0..n {
                    m[i][c] += k * m[j][c];
                }
                for row in m.iter_mut() {
                    row[j] -= k * row[i];
                }
            }
            assert_eq!(coexistence(&m), want, "n={n} {m:?}");
        }
    }
}

#[test]
fn silence_is_stable_when_everything_dies() {
    let mut e = MusicEcosystem::new(0.01).unwrap();
    e.add_species(
        MusicalSpecies::new("x", 1.0)
            .growth_rate(0.0)
            .death_rate(1.0)
            .interaction(vec![-1.0]),
    );
    assert_eq!(
        find_fixed_points(&e).unwrap()[0].stability,
        Stability::Stable
    );
}

#[test]
fn mismatched_input_does_not_panic() {
    assert!(MusicEcosystem::new(f64::NAN).is_err());
    let s = vec![
        MusicalSpecies::new("a", 1.0).scale(vec![250]),
        MusicalSpecies::new("b", 1.0),
    ];
    assert!(!population_to_chord(&s, &[1.0]).is_empty());
    let mut e = eco(&[vec![-1.0]]);
    e.run(2).unwrap();
    e.add_species(MusicalSpecies::new("late", 1.0).scale(vec![250]));
    assert!(ecosystem_to_midi(&e).is_ok());
    let solver = LotkaVolterra::from_species(&eco(&[vec![-1.0]]).species).unwrap();
    assert!(solver.step(&[], 0.1).is_err());
}
