//! Face clustering: DBSCAN over cosine distance on L2-normalised embeddings.

use rayon::prelude::*;

use crate::vecmath::dot;

pub const NOISE: i64 = -1;

/// Indices of all points within `eps` cosine distance of each point (incl. itself).
pub fn neighbours(embs: &[Vec<f32>], eps: f32) -> Vec<Vec<u32>> {
    let min_sim = 1.0 - eps;
    (0..embs.len())
        .into_par_iter()
        .map(|i| {
            let a = &embs[i];
            (0..embs.len()).filter(|&j| dot(a, &embs[j]) >= min_sim).map(|j| j as u32).collect()
        })
        .collect()
}

/// Classic DBSCAN. Returns a label per point; `NOISE` for unclustered points.
/// `min_pts` counts the point itself (2 = any pair of matching faces forms a cluster).
pub fn dbscan(embs: &[Vec<f32>], eps: f32, min_pts: usize) -> Vec<i64> {
    let nb = neighbours(embs, eps);
    let mut labels = vec![i64::MIN; embs.len()]; // MIN = unvisited
    let mut next = 0i64;
    for i in 0..embs.len() {
        if labels[i] != i64::MIN {
            continue;
        }
        if nb[i].len() < min_pts {
            labels[i] = NOISE;
            continue;
        }
        let c = next;
        next += 1;
        labels[i] = c;
        let mut stack: Vec<u32> = nb[i].clone();
        while let Some(j) = stack.pop() {
            let j = j as usize;
            if labels[j] == NOISE {
                labels[j] = c; // border point
            }
            if labels[j] != i64::MIN {
                continue;
            }
            labels[j] = c;
            if nb[j].len() >= min_pts {
                stack.extend(nb[j].iter().copied());
            }
        }
    }
    labels
}

/// For each query, the label of its nearest reference (if within `eps`).
/// Used to attach new faces to people the user already confirmed/named.
pub fn nearest_label(queries: &[Vec<f32>], refs: &[(Vec<f32>, i64)], eps: f32) -> Vec<Option<(i64, f32)>> {
    queries
        .par_iter()
        .map(|q| {
            refs.iter()
                .map(|(r, l)| (*l, 1.0 - dot(q, r)))
                .filter(|(_, d)| *d <= eps)
                .min_by(|a, b| a.1.total_cmp(&b.1))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(a: f32) -> Vec<f32> {
        vec![a.cos(), a.sin()]
    }

    #[test]
    fn two_clusters_and_noise() {
        let pts = vec![unit(0.0), unit(0.05), unit(0.1), unit(1.5), unit(1.55), unit(3.0)];
        let l = dbscan(&pts, 0.02, 2);
        assert_eq!(l[0], l[1]);
        assert_eq!(l[1], l[2]);
        assert_eq!(l[3], l[4]);
        assert_ne!(l[0], l[3]);
        assert_eq!(l[5], NOISE);
    }
}
