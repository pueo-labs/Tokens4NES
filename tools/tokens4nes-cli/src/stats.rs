//! Interval estimates for quality receipts.
//!
//! Positions inside one prompt, story or drawing are not independent, so a
//! headline rate gets two intervals: the Wilson score interval, which treats
//! every position as independent, and a percentile bootstrap that resamples
//! whole clusters. The bootstrap uses a fixed xorshift seed so receipts are
//! reproducible byte for byte.

/// 95% two-sided normal quantile.
pub const Z95: f64 = 1.959_963_984_540_054;

/// Wilson score interval for `k` successes out of `n` trials, as fractions.
pub fn wilson(k: usize, n: usize, z: f64) -> (f64, f64) {
    if n == 0 {
        return (0.0, 1.0);
    }
    let n_f = n as f64;
    let p = k as f64 / n_f;
    let z2 = z * z;
    let denom = 1.0 + z2 / n_f;
    let centre = (p + z2 / (2.0 * n_f)) / denom;
    let half = z * ((p * (1.0 - p) / n_f) + z2 / (4.0 * n_f * n_f)).sqrt() / denom;
    ((centre - half).max(0.0), (centre + half).min(1.0))
}

struct XorShift(u64);

impl XorShift {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Percentile bootstrap over clusters of `(successes, trials)`. Each resample
/// draws as many clusters as there are, with replacement, and pools them.
/// Returns the 2.5th and 97.5th percentiles of the pooled rate.
pub fn cluster_bootstrap(clusters: &[(usize, usize)], resamples: usize, seed: u64) -> (f64, f64) {
    if clusters.is_empty() || resamples == 0 {
        return (0.0, 1.0);
    }
    let mut rng = XorShift(seed | 1);
    let mut rates: Vec<f64> = (0..resamples)
        .map(|_| {
            let (mut k, mut n) = (0usize, 0usize);
            for _ in 0..clusters.len() {
                let (ck, cn) = clusters[rng.below(clusters.len())];
                k += ck;
                n += cn;
            }
            if n == 0 { 0.0 } else { k as f64 / n as f64 }
        })
        .collect();
    rates.sort_by(f64::total_cmp);
    let at = |q: f64| rates[((q * (resamples - 1) as f64).round() as usize).min(resamples - 1)];
    (at(0.025), at(0.975))
}

/// Percentile bootstrap of a pooled ratio `sum(num) / sum(den)` over clusters,
/// for rates such as bits per byte where each cluster carries its own totals.
pub fn cluster_bootstrap_ratio(clusters: &[(f64, f64)], resamples: usize, seed: u64) -> (f64, f64) {
    if clusters.is_empty() || resamples == 0 {
        return (0.0, 0.0);
    }
    let mut rng = XorShift(seed | 1);
    let mut rates: Vec<f64> = (0..resamples)
        .map(|_| {
            let (mut num, mut den) = (0.0f64, 0.0f64);
            for _ in 0..clusters.len() {
                let (n, d) = clusters[rng.below(clusters.len())];
                num += n;
                den += d;
            }
            if den == 0.0 { 0.0 } else { num / den }
        })
        .collect();
    rates.sort_by(f64::total_cmp);
    let at = |q: f64| rates[((q * (resamples - 1) as f64).round() as usize).min(resamples - 1)];
    (at(0.025), at(0.975))
}

/// Percentile bootstrap of a mean over clusters of per-position values.
pub fn cluster_bootstrap_mean(clusters: &[Vec<f64>], resamples: usize, seed: u64) -> (f64, f64) {
    if clusters.is_empty() || resamples == 0 {
        return (0.0, 0.0);
    }
    let mut rng = XorShift(seed | 1);
    let mut means: Vec<f64> = (0..resamples)
        .map(|_| {
            let (mut sum, mut count) = (0.0f64, 0usize);
            for _ in 0..clusters.len() {
                let c = &clusters[rng.below(clusters.len())];
                sum += c.iter().sum::<f64>();
                count += c.len();
            }
            if count == 0 { 0.0 } else { sum / count as f64 }
        })
        .collect();
    means.sort_by(f64::total_cmp);
    let at = |q: f64| means[((q * (resamples - 1) as f64).round() as usize).min(resamples - 1)];
    (at(0.025), at(0.975))
}

/// Bootstrap a ratio of totals. Each pair belongs to one independent unit.
pub fn interval(pairs: impl Iterator<Item = (f64, f64)>) -> (f64, f64) {
    cluster_bootstrap_ratio(&pairs.collect::<Vec<_>>(), 10_000, 0x7433)
}

pub struct LanguageSample {
    pub top5: usize,
    pub kl: f64,
    pub positions: usize,
    pub float_bits: f64,
    pub bytes: usize,
}

// Keep log-derived results at the same precision as the point estimates.
pub fn reported(pairs: impl Iterator<Item = (f64, f64)>) -> [f64; 2] {
    let (low, high) = interval(pairs);
    [low, high].map(|v| (v * 1e6).round() / 1e6)
}

pub fn language_intervals(rows: &[LanguageSample]) -> serde_json::Value {
    serde_json::json!({
        "top5_pct": reported(rows.iter().map(|r| (100. * r.top5 as f64, r.positions as f64))),
        "kl_float_to_int_nats": reported(rows.iter().map(|r| (r.kl, r.positions as f64))),
        "float_bpb": reported(rows.iter().map(|r| (r.float_bits, r.bytes as f64))),
    })
}

/// Holm-Bonferroni step-down adjusted p-values (FWER control for primary claims).
pub fn holm_bonferroni_adjust(p_values: &[f64]) -> Vec<f64> {
    let m = p_values.len();
    if m == 0 {
        return Vec::new();
    }
    let mut order: Vec<usize> = (0..m).collect();
    order.sort_by(|&a, &b| p_values[a].total_cmp(&p_values[b]));
    let mut adj = vec![0.0_f64; m];
    let mut running_max = 0.0_f64;
    for (rank, &idx) in order.iter().enumerate() {
        let mult = (m - rank) as f64;
        let val = (p_values[idx].clamp(0.0, 1.0) * mult).min(1.0);
        running_max = running_max.max(val);
        adj[idx] = running_max;
    }
    adj
}

/// Benjamini-Hochberg step-up adjusted q-values (FDR control for exploratory screens).
pub fn benjamini_hochberg_adjust(p_values: &[f64]) -> Vec<f64> {
    let m = p_values.len();
    if m == 0 {
        return Vec::new();
    }
    let mut order: Vec<usize> = (0..m).collect();
    order.sort_by(|&a, &b| p_values[a].total_cmp(&p_values[b]));
    let mut adj = vec![0.0_f64; m];
    let mut running_min = 1.0_f64;
    for (rev_idx, &orig_idx) in order.iter().enumerate().rev() {
        let rank = (rev_idx + 1) as f64;
        let val = (p_values[orig_idx].clamp(0.0, 1.0) * (m as f64) / rank).min(1.0);
        running_min = running_min.min(val);
        adj[orig_idx] = running_min;
    }
    adj
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wilson_matches_published_reference() {
        // Newcombe (1998), example: 81 of 263 gives 0.2553 to 0.3662.
        let (lo, hi) = wilson(81, 263, Z95);
        assert!(
            (lo - 0.2553).abs() < 5e-4 && (hi - 0.3662).abs() < 5e-4,
            "{lo} {hi}"
        );
        let (lo, hi) = wilson(0, 10, Z95);
        assert!(lo == 0.0 && (hi - 0.2775).abs() < 5e-4, "{hi}");
    }

    #[test]
    fn bootstrap_is_deterministic_and_brackets_the_rate() {
        let clusters = [(46, 48), (47, 48), (45, 48), (48, 48), (46, 48)];
        let a = cluster_bootstrap(&clusters, 2000, 7);
        assert_eq!(a, cluster_bootstrap(&clusters, 2000, 7));
        let rate = 232.0 / 240.0;
        assert!(a.0 <= rate && rate <= a.1, "{a:?}");
    }

    #[test]
    fn identical_clusters_give_a_point_interval() {
        let clusters = vec![vec![0.5, 0.5]; 4];
        assert_eq!(cluster_bootstrap_mean(&clusters, 500, 3), (0.5, 0.5));
    }

    #[test]
    fn holm_and_bh_match_textbook_values() {
        // Unsorted p-values: [0.04, 0.01, 0.03, 0.20]
        // Sorted order: 0.01 (idx 1), 0.03 (idx 2), 0.04 (idx 0), 0.20 (idx 3)
        // Holm: 0.01*4=0.04, 0.03*3=0.09, 0.04*2=0.08->max 0.09, 0.20*1=0.20
        let p = [0.04, 0.01, 0.03, 0.20];
        let holm = holm_bonferroni_adjust(&p);
        assert!((holm[1] - 0.04).abs() < 1e-12);
        assert!((holm[2] - 0.09).abs() < 1e-12);
        assert!((holm[0] - 0.09).abs() < 1e-12);
        assert!((holm[3] - 0.20).abs() < 1e-12);

        // BH: rank 4: 0.20*4/4=0.20, rank 3: 0.04*4/3=0.05333,
        // rank 2: 0.03*4/2=0.06->min 0.05333, rank 1: 0.01*4/1=0.04
        let bh = benjamini_hochberg_adjust(&p);
        assert!((bh[1] - 0.04).abs() < 1e-12);
        assert!((bh[2] - (0.04 * 4.0 / 3.0)).abs() < 1e-12);
        assert!((bh[0] - (0.04 * 4.0 / 3.0)).abs() < 1e-12);
        assert!((bh[3] - 0.20).abs() < 1e-12);
    }
}
