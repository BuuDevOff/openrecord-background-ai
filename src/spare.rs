//! Memory kept from one picture to the next, so that a picture that comes
//! asks the system for none: planes of numbers, and the tables that say
//! where the pixels of one size lie in another.
//!
//! Each thread has its own. What is kept is bounded, and goes when the thread
//! ends or [`clear`] is called.

use std::cell::RefCell;
use std::rc::Rc;

/// The most planes kept, and the largest one, in numbers.
const PLANES: usize = 24;
const LARGEST: usize = 1 << 20;

/// The most tables kept.
const TABLES: usize = 16;

/// For each pixel of one size, the two of another it lies between and how
/// far it is from the first.
pub type Lerps = Rc<[(usize, usize, f32)]>;

#[derive(Default)]
struct Kept {
    planes: Vec<Vec<f32>>,
    lerps: Vec<((usize, usize), Lerps)>,
}

thread_local! {
    static KEPT: RefCell<Kept> = RefCell::default();
}

/// An empty plane with room for `len` numbers.
#[must_use]
pub fn plane(len: usize) -> Vec<f32> {
    let kept = KEPT.with_borrow_mut(|kept| {
        // The smallest that fits: a large one is not spent on a line.
        let fits = kept.planes.iter().enumerate();
        let fits = fits.filter(|(_, plane)| plane.capacity() >= len);
        let best = fits.min_by_key(|(_, plane)| plane.capacity());
        best.map(|(at, _)| at).map(|at| kept.planes.swap_remove(at))
    });
    kept.unwrap_or_else(|| Vec::with_capacity(len))
}

/// A plane that is not needed any more, for the next [`plane`].
pub fn give(mut plane: Vec<f32>) {
    plane.clear();
    if plane.capacity() == 0 || plane.capacity() > LARGEST {
        return;
    }
    KEPT.with_borrow_mut(|kept| {
        if kept.planes.len() < PLANES {
            kept.planes.push(plane);
        }
    });
}

/// The table from `from` pixels to `to`, made by `make` the first time.
pub fn lerps(from: usize, to: usize, make: impl FnOnce() -> Lerps) -> Lerps {
    KEPT.with_borrow_mut(|kept| {
        if let Some((_, table)) = kept.lerps.iter().find(|(key, _)| *key == (from, to)) {
            return Rc::clone(table);
        }
        if kept.lerps.len() >= TABLES {
            kept.lerps.remove(0);
        }
        let table = make();
        kept.lerps.push(((from, to), Rc::clone(&table)));
        table
    })
}

/// Free what this thread keeps.
pub fn clear() {
    KEPT.with_borrow_mut(|kept| *kept = Kept::default());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plane_given_back_is_the_next_one_and_no_more_than_a_few_are_kept() {
        clear();
        let mut first = plane(100);
        first.push(1.0);
        let place = first.as_ptr();
        give(first);
        let again = plane(60);
        assert!(again.is_empty() && again.as_ptr() == place);
        give(again);
        for _ in 0..100 {
            give(Vec::with_capacity(8));
        }
        assert_eq!(KEPT.with_borrow(|kept| kept.planes.len()), PLANES);
        give(Vec::with_capacity(LARGEST + 1));
        clear();
        assert_eq!(KEPT.with_borrow(|kept| kept.planes.len()), 0);
    }
}
