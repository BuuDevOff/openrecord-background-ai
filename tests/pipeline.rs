//! Pictures through the whole filter, with a segmenter made up for the tests
//! in place of a model.

mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use background_ai::filter::{Done, Filter, Notice};
use background_ai::model::NoModel;
use background_ai::settings::{Background, Mode, Settings};
use common::{at, scene, Counts, Synthetic, PERSON, ROOM};

const SIZE: (usize, usize) = (640, 360);
const FRAME: u64 = 33_334;
const LEFT: (f32, f32) = (0.3, 0.5);
const RIGHT: (f32, f32) = (0.7, 0.5);

fn settings(background: Background) -> Settings {
    Settings {
        background,
        color: [1, 2, 3],
        ..Settings::default()
    }
}

fn filter(model: Synthetic, settings: Settings) -> Filter {
    Filter::new(Path::new("."), Arc::new(model), settings)
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_picture_that_comes_once_has_its_background_changed() {
    // Longer than a frame, as a model that is loaded from a file.
    let counts = Arc::new(Counts::default());
    let mut model = Synthetic::with(&counts);
    model.loads_for = Duration::from_millis(200);
    let mut filter = filter(model, settings(Background::Color));
    let mut picture = scene(SIZE, LEFT);
    assert_eq!(
        filter.filter(0, 5_000_000, SIZE, &mut picture),
        Done::Filtered
    );
    assert_eq!(at(&picture, SIZE.0, 192, 180), PERSON);
    assert_eq!(at(&picture, SIZE.0, 500, 180), [1, 2, 3, 255]);
    assert_eq!(at(&picture, SIZE.0, 5, 5), [1, 2, 3, 255]);
    // The edge is where the picture has it, to a pixel or two: the disc has
    // a radius of 90 around 192.
    let kept = |x| at(&picture, SIZE.0, x, 180)[0] > 100;
    assert!(kept(192 + 87) && !kept(192 + 93), "the edge moved");
}

#[test]
fn each_background_is_drawn_and_can_be_changed_while_it_runs() {
    let folder = std::env::temp_dir().join(format!("or-bg-pipe-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    image::RgbImage::from_pixel(64, 64, image::Rgb([200, 10, 200]))
        .save(folder.join("beach.png"))
        .unwrap();
    let (model, _) = Synthetic::new();
    let mut filter = Filter::new(&folder, model, settings(Background::Transparent));
    let mut time = 0;
    let mut one = |filter: &mut Filter| {
        time += FRAME;
        let mut picture = scene(SIZE, LEFT);
        assert_eq!(filter.filter(0, time, SIZE, &mut picture), Done::Filtered);
        assert_eq!(at(&picture, SIZE.0, 192, 180), PERSON);
        at(&picture, SIZE.0, 600, 30)
    };
    assert_eq!(one(&mut filter)[3], 0);
    filter.set(settings(Background::Blur));
    let room = one(&mut filter);
    let near = |a: [u8; 4], b: [u8; 4]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 4);
    assert!(near(room, ROOM), "{room:?}");
    filter.set(Settings {
        picture: "beach.png".into(),
        ..settings(Background::Picture)
    });
    assert_eq!(one(&mut filter), [200, 10, 200, 255]);
    assert!(filter.notices().is_empty());
    // A picture that is not there: the color, and the user is told once.
    filter.set(Settings {
        picture: "none.png".into(),
        ..settings(Background::Picture)
    });
    assert_eq!(one(&mut filter), [1, 2, 3, 255]);
    assert_eq!(one(&mut filter), [1, 2, 3, 255]);
    let notices = filter.notices();
    assert!(
        matches!(notices[..], [Notice::BadPicture(_)]),
        "{notices:?}"
    );
    // Put there afterwards, it is found.
    std::fs::copy(folder.join("beach.png"), folder.join("none.png")).unwrap();
    filter.look();
    assert_eq!(one(&mut filter), [200, 10, 200, 255]);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_still_picture_asks_nothing_more_of_the_model() {
    let (model, counts) = Synthetic::new();
    let mut filter = Filter::new(Path::new("."), model, settings(Background::Blur));
    for n in 1..=60 {
        filter.filter(0, n * FRAME, SIZE, &mut scene(SIZE, LEFT));
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(
        counts.runs() <= 3,
        "{} runs for a still picture",
        counts.runs()
    );
    let before = counts.runs();
    // The person moves: asked again, and the mask follows.
    let mut now = 61;
    until("the mask never followed", || {
        let mut picture = scene(SIZE, RIGHT);
        filter.filter(0, now * FRAME, SIZE, &mut picture);
        now += 1;
        at(&picture, SIZE.0, 448, 180) == PERSON
    });
    assert!(counts.runs() > before);
}

#[test]
fn a_mask_that_trembles_on_a_still_person_is_steadied() {
    let spread = |smoothing: f32| {
        let counts = Arc::new(Counts::default());
        let mut model = Synthetic::with(&counts);
        model.trembles = 0.4;
        let mut filter = filter(
            model,
            Settings {
                smoothing,
                feather: 1.0,
                sensitivity: 0.5,
                mode: Mode::Quality,
                ..settings(Background::Transparent)
            },
        );
        let mut seen = Vec::new();
        for n in 1..=90 {
            let mut picture = scene(SIZE, LEFT);
            // A light that changes a little: the model is asked each time.
            for pixel in picture.as_chunks_mut::<4>().0 {
                pixel[1] = pixel[1].saturating_add(if n % 2 == 0 { 12 } else { 0 });
            }
            let ran = counts.runs();
            filter.filter(0, n * FRAME, SIZE, &mut picture);
            // On a busy computer it is not asked for each one.
            let deadline = Instant::now() + Duration::from_millis(100);
            while counts.runs() == ran && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(1));
            }
            std::thread::sleep(Duration::from_millis(3));
            if n > 45 {
                seen.push(at(&picture, SIZE.0, 192, 180)[3]);
            }
        }
        assert!(counts.runs() > 40, "asked {} times only", counts.runs());
        seen.iter().max().unwrap() - seen.iter().min().unwrap()
    };
    let (without, with) = (spread(0.0), spread(1.0));
    assert!(without > 60, "nothing to steady: {without}");
    assert!(with * 4 < without, "{with} smoothed, {without} not");
}

#[test]
fn a_slow_model_never_holds_a_moving_picture_up_and_gets_the_newest() {
    let counts = Arc::new(Counts::default());
    let mut model = Synthetic::with(&counts);
    model.takes = Duration::from_millis(80);
    let mut filter = filter(model, settings(Background::Color));
    filter.filter(0, FRAME, SIZE, &mut scene(SIZE, LEFT));
    let mut slowest = Duration::ZERO;
    let began = Instant::now();
    for n in 2..=60_u64 {
        let place = 0.3 + 0.4 * (n as f32 / 60.0);
        let mut picture = scene(SIZE, (place, 0.5));
        let start = Instant::now();
        filter.filter(0, n * FRAME, SIZE, &mut picture);
        slowest = slowest.max(start.elapsed());
        std::thread::sleep(Duration::from_millis(33).saturating_sub(start.elapsed()));
    }
    assert!(
        slowest < Duration::from_millis(70),
        "held up by {slowest:?}"
    );
    // Balanced: it rests as long as it works, so half the time at most.
    let runs = u32::try_from(counts.runs()).unwrap();
    let most = began.elapsed().as_millis() / 160 + 3;
    assert!(u128::from(runs) <= most, "{runs} runs, {most} at most");
    assert!(runs >= 4, "{runs} runs");
}

#[test]
fn the_model_is_there_only_while_a_source_is_filtered() {
    let (model, counts) = Synthetic::new();
    let mut filter = Filter::new(Path::new("."), model, settings(Background::Blur));
    assert!(!filter.works());
    filter.filter(3, FRAME, SIZE, &mut scene(SIZE, LEFT));
    filter.filter(4, FRAME, SIZE, &mut scene(SIZE, RIGHT));
    assert_eq!(counts.alive(), 1, "one for both");
    filter.end(3);
    let mut picture = scene(SIZE, RIGHT);
    assert_eq!(
        filter.filter(4, 2 * FRAME, SIZE, &mut picture),
        Done::Filtered
    );
    assert_eq!(at(&picture, SIZE.0, 448, 180), PERSON);
    filter.end(4);
    assert!(!filter.works());
    until("the model was not freed", || counts.alive() == 0);
    // And again.
    filter.filter(5, FRAME, SIZE, &mut scene(SIZE, LEFT));
    assert_eq!(counts.alive(), 1);
}

#[test]
fn each_source_has_its_own_mask_and_may_change_its_size() {
    let (model, _) = Synthetic::new();
    let mut filter = Filter::new(Path::new("."), model, settings(Background::Color));
    let upright = (360, 640);
    let (mut left, mut right) = (scene(SIZE, LEFT), scene(upright, (0.5, 0.8)));
    assert_eq!(filter.filter(1, FRAME, SIZE, &mut left), Done::Filtered);
    assert_eq!(filter.filter(2, FRAME, upright, &mut right), Done::Filtered);
    assert_eq!(at(&left, SIZE.0, 192, 180), PERSON);
    assert_eq!(at(&right, 360, 180, 512), PERSON);
    assert_eq!(at(&right, 360, 180, 100), [1, 2, 3, 255]);
    // The first one is turned.
    let mut turned = scene(upright, (0.5, 0.2));
    assert_eq!(
        filter.filter(1, 2 * FRAME, upright, &mut turned),
        Done::Filtered
    );
    assert_eq!(at(&turned, 360, 180, 128), PERSON);
    assert_eq!(at(&turned, 360, 180, 500), [1, 2, 3, 255]);
}

#[test]
fn before_the_first_mask_the_room_is_covered() {
    let counts = Arc::new(Counts::default());
    for background in [Background::Color, Background::Blur, Background::Transparent] {
        let mut model = Synthetic::with(&counts);
        model.loads_for = Duration::from_secs(4);
        let mut filter = filter(model, settings(background.clone()));
        let mut picture = scene(SIZE, LEFT);
        let start = Instant::now();
        assert_eq!(filter.filter(0, FRAME, SIZE, &mut picture), Done::Covered);
        // Well under the 2 seconds after which OpenRecord stops a plugin.
        assert!(start.elapsed() < Duration::from_millis(1600));
        // Out of focus, the middle of a large plain disc is as it was; its
        // edge is not.
        assert_ne!(
            at(&picture, SIZE.0, 192 + 88, 180),
            PERSON,
            "{background:?}"
        );
    }
}

#[test]
fn a_model_that_fails_leaves_the_picture_and_says_so_once() {
    let counts = Arc::new(Counts::default());
    let mut model = Synthetic::with(&counts);
    model.fails = true;
    let mut filter = filter(model, settings(Background::Color));
    for n in 1..=5 {
        let mut picture = scene(SIZE, LEFT);
        assert_eq!(
            filter.filter(0, n * FRAME, SIZE, &mut picture),
            Done::Untouched
        );
        assert_eq!(picture, scene(SIZE, LEFT));
    }
    assert_eq!(counts.runs(), 1);
    assert!(!filter.works());
    let why = NoModel::Unusable("made to fail".into());
    assert_eq!(filter.notices(), [Notice::NoModel(why)]);
}

#[test]
fn the_mode_and_the_inference_size_set_what_the_model_is_given() {
    for (mode, size, long) in [
        (Mode::Performance, 0, 128),
        (Mode::Quality, 0, 256),
        (Mode::Performance, 600, 300),
    ] {
        let (model, counts) = Synthetic::new();
        let chosen = Settings {
            mode,
            inference_size: size,
            ..settings(Background::Blur)
        };
        let mut filter = Filter::new(Path::new("."), model, chosen);
        filter.filter(0, FRAME, SIZE, &mut scene(SIZE, LEFT));
        assert_eq!(counts.inputs.lock().unwrap()[0].0, long);
    }
}
