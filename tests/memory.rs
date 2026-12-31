//! Once it runs, the thread that draws asks the system for no memory when a
//! picture comes: what it needs is kept from one picture to the next.
//!
//! The thread of the model is not counted here: the engine asks for memory
//! at each run of a model.

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::Path;

use background_ai::filter::{Done, Filter};
use background_ai::settings::{Background, Mode, Settings};
use common::{scene, Synthetic};

thread_local! {
    /// How many times this thread asked for memory.
    static ASKED: Cell<u64> = const { Cell::new(0) };
}

struct Counting;

// SAFETY: every call goes to the allocator of the system as it came; the
// counter is a number of this thread with nothing to free.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ASKED.with(|asked| asked.set(asked.get() + 1));
        // SAFETY: the caller's contract, handed on.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: the caller's contract, handed on.
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ASKED.with(|asked| asked.set(asked.get() + 1));
        // SAFETY: the caller's contract, handed on.
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

const SIZE: (usize, usize) = (1280, 720);
const FRAME: u64 = 33_334;

#[test]
fn a_picture_that_comes_asks_for_no_memory_once_the_filter_runs() {
    // The person goes left and right, so each picture differs from the last.
    let pictures: Vec<Vec<u8>> = (0..8_u8)
        .map(|n| scene(SIZE, (0.3 + 0.05 * f32::from(n.min(8 - n)), 0.5)))
        .collect();
    for background in [Background::Blur, Background::Color, Background::Transparent] {
        for mode in [Mode::Performance, Mode::Balanced, Mode::Quality] {
            let settings = Settings {
                background: background.clone(),
                mode,
                ..Settings::default()
            };
            let (model, _) = Synthetic::new();
            let mut filter = Filter::new(Path::new("."), model, settings);
            let mut picture = pictures[0].clone();
            let mut asked = 0;
            for n in 0..120_usize {
                picture.copy_from_slice(&pictures[n % pictures.len()]);
                let before = ASKED.with(Cell::get);
                let done = filter.filter(0, (n as u64 + 1) * FRAME, SIZE, &mut picture);
                // The first ones fill what is kept.
                if n >= 40 {
                    asked += ASKED.with(Cell::get) - before;
                    assert_eq!(done, Done::Filtered);
                }
                // The time of a picture, for the thread of the model to answer.
                std::thread::sleep(std::time::Duration::from_millis(4));
            }
            println!("{background:?}, {mode:?}: asked {asked} times in 80 pictures");
            assert_eq!(asked, 0, "{background:?}, {mode:?}");
        }
    }
}
