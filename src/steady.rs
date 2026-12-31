//! Masks steadied over time: one that trembles on a still picture is calmed,
//! and one that moves with the picture follows at once.

use crate::refine::boxed;
use crate::spare::{self, give};

/// The longest a mask takes to settle, in seconds, at full smoothing.
const SLOWEST: f32 = 0.4;

/// The change of brightness that is noise, and how much more takes a mask as it
/// comes.
const NOISE: f32 = 0.015;
const MOVED: f32 = 0.065;

/// The most a light that flickers changes the whole picture by.
const FLICKER: f32 = 0.05;

/// How far from the model's own mask one may be and count as settled.
const SETTLED: f32 = 0.02;

/// The last mask of one source.
#[derive(Debug, Default)]
pub struct Steady {
    size: (usize, usize),
    mask: Vec<f32>,
    luma: Vec<f32>,
    time_us: u64,
}

impl Steady {
    /// Take in `mask`, the model's for the picture whose brightness is `luma`,
    /// and leave the steadied one in its place. `smoothing` is from 0 to one.
    /// Says whether both agree: while they do not, the same picture is worth
    /// another round.
    pub fn take(
        &mut self,
        mask: &mut [f32],
        luma: &[f32],
        size: (usize, usize),
        time_us: u64,
        smoothing: f32,
    ) -> bool {
        let known = self.size == size && self.mask.len() == mask.len();
        let mut settled = true;
        if known && smoothing > 0.0 {
            #[expect(clippy::cast_precision_loss, reason = "a short time")]
            let passed = time_us.saturating_sub(self.time_us) as f32 / 1e6;
            let calm = 1.0 - (-passed / (SLOWEST * smoothing)).exp();
            let changes = luma.iter().zip(&self.luma).map(|(new, old)| new - old);
            // What changes everywhere alike is the light, not a move.
            #[expect(clippy::cast_precision_loss, reason = "a small picture")]
            let light = changes.clone().sum::<f32>() / luma.len().max(1) as f32;
            let light = light.clamp(-FLICKER, FLICKER);
            let mut each = spare::plane(luma.len());
            each.extend(changes.map(|change| (change - light).abs()));
            // What is around a pixel that moved moved too.
            let moves = boxed(&each, size, 2);
            give(each);
            for ((new, old), moved) in mask.iter_mut().zip(&self.mask).zip(&moves) {
                let follow = ((moved - NOISE) / MOVED).min(1.0).max(calm);
                let steadied = old + (*new - old) * follow;
                settled &= (*new - steadied).abs() < SETTLED;
                *new = steadied;
            }
            give(moves);
        }
        self.size = size;
        self.time_us = time_us;
        self.mask.clear();
        self.mask.extend_from_slice(mask);
        self.luma.clear();
        self.luma.extend_from_slice(luma);
        settled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (usize, usize) = (16, 9);
    const FRAME: u64 = 33_333;

    fn flat(value: f32) -> Vec<f32> {
        vec![value; SIZE.0 * SIZE.1]
    }

    #[test]
    fn a_trembling_mask_is_calmed_on_a_still_picture() {
        let mut steady = Steady::default();
        let mut widest = 0.0_f32;
        for n in 0..60 {
            let mut mask = flat(if n % 2 == 0 { 0.4 } else { 0.6 });
            steady.take(&mut mask, &flat(0.5), SIZE, n * FRAME, 1.0);
            if n > 30 {
                widest = widest.max((mask[0] - 0.5).abs());
            }
        }
        assert!(widest < 0.02, "still trembles by {widest}");
    }

    #[test]
    fn a_mask_follows_a_picture_that_moves_and_a_still_one_settles() {
        let mut steady = Steady::default();
        assert!(steady.take(&mut flat(0.0), &flat(0.2), SIZE, 0, 1.0));
        let mut moved = flat(1.0);
        assert!(steady.take(&mut moved, &flat(0.9), SIZE, FRAME, 1.0));
        assert!(moved[0] > 0.99);
        // Corrected without a move: slowly, and it says so until it is done.
        let mut rounds = 0;
        while !steady.take(&mut flat(0.0), &flat(0.9), SIZE, (rounds + 2) * FRAME, 1.0) {
            rounds += 1;
            assert!(rounds < 100, "never settles");
        }
        assert!(rounds > 5, "not smoothed: {rounds}");
    }

    #[test]
    fn without_smoothing_or_at_another_size_the_mask_is_the_models() {
        let mut steady = Steady::default();
        steady.take(&mut flat(0.0), &flat(0.5), SIZE, 0, 0.0);
        let mut mask = flat(1.0);
        assert!(steady.take(&mut mask, &flat(0.5), SIZE, FRAME, 0.0));
        assert_eq!(mask, flat(1.0));
        let mut turned = vec![0.0; SIZE.0 * SIZE.1];
        let luma = flat(0.5);
        steady.take(&mut turned, &luma, (SIZE.1, SIZE.0), 2 * FRAME, 1.0);
        assert!(turned.iter().all(|value| *value == 0.0));
    }
}
