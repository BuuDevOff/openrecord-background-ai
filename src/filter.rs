//! From the picture of a source to the same over its new background.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::compose::{background, blurred_with, compose_with, curve, Back, Room, Scratch};
use crate::model::{ModelSource, NoModel};
use crate::refine::Matte;
use crate::settings::{stamp, Background, Settings, Stamp};
use crate::small::{change, fitted, Change, Rgb, Shrinker};
use crate::spare;
use crate::worker::{Job, Worker};

/// The longest a picture waits for its own mask. OpenRecord shows the source
/// as it is after half a second, still takes the picture when it comes, and
/// stops a plugin that keeps one for 2 seconds.
const PATIENCE: Duration = Duration::from_millis(1200);

/// The most small pictures of before kept for a source.
const SPARES: usize = 4;

/// After a pause of this long, in microseconds, a picture may be the last for
/// long: a picture that does not change comes once.
const PAUSE_US: u64 = 250_000;

/// Something the user has to know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    NoModel(NoModel),
    /// No background picture is chosen.
    NoPicture,
    /// The one chosen cannot be read, and why.
    BadPicture(String),
}

/// What became of a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Done {
    /// Its background is the one chosen.
    Filtered,
    /// There is no mask yet: all of it is background.
    Covered,
    /// There is no model: it is as it came.
    Untouched,
}

/// What is kept of one source.
struct Source {
    size: (usize, usize),
    /// The picture last given to the model, small.
    given: Option<Arc<Rgb>>,
    given_at: u64,
    number: u64,
    /// The first picture of what it shows now: a mask from before is of
    /// something else.
    since: u64,
    /// The next picture is given whether it changed or not.
    again: bool,
    matte: Option<(u64, Arc<Matte>)>,
    settled: bool,
    took: Duration,
    seen_at: u64,
    /// The room out of focus, for a picture given and a matte.
    room: Option<((u64, u64), Room)>,
    /// The background picture at the size of the source.
    picture: Option<Vec<u8>>,
    shrinker: Shrinker,
    /// Small pictures of before: the next one is made in one that nobody
    /// holds any more. The thread of the model may still hold some.
    spares: Vec<Arc<Rgb>>,
}

impl Source {
    fn new(size: (usize, usize), number: u64) -> Self {
        Self {
            size,
            given: None,
            given_at: 0,
            number,
            since: number,
            again: true,
            matte: None,
            settled: false,
            took: Duration::ZERO,
            seen_at: 0,
            room: None,
            picture: None,
            shrinker: Shrinker::default(),
            spares: Vec::with_capacity(SPARES),
        }
    }
}

/// The sources the plugin filters, and the model while there is one.
pub struct Filter {
    folder: PathBuf,
    model: Arc<dyn ModelSource>,
    settings: Settings,
    curve: [u8; 256],
    /// Each is taken out while its picture is worked on.
    sources: BTreeMap<u32, Option<Source>>,
    /// Memory for the drawing, and the matte of a source without one yet.
    scratch: Scratch,
    nothing: Matte,
    worker: Option<Worker>,
    /// The model that failed, not tried again until it changes.
    failed: Option<(Stamp, Stamp)>,
    /// The state of the background picture's file.
    picture: Stamp,
    /// How long pictures may still wait, and since when it is known.
    patience: (Duration, Instant),
    notices: Vec<Notice>,
}

impl Filter {
    /// One that filters nothing yet. `folder` is where the background picture
    /// is looked for.
    #[must_use]
    pub fn new(folder: &Path, model: Arc<dyn ModelSource>, settings: Settings) -> Self {
        let mut filter = Self {
            folder: folder.to_owned(),
            model,
            curve: curve(&settings),
            settings,
            sources: BTreeMap::new(),
            scratch: Scratch::default(),
            nothing: Matte::nothing(),
            worker: None,
            failed: None,
            picture: None,
            patience: (PATIENCE, Instant::now()),
            notices: Vec::new(),
        };
        filter.picture = stamp(&filter.picture_file());
        filter
    }

    /// Other settings, from the next picture on.
    pub fn set(&mut self, settings: Settings) {
        self.curve = curve(&settings);
        self.settings = settings;
        self.picture = stamp(&self.picture_file());
        for source in self.sources.values_mut().flatten() {
            source.again = true;
            source.room = None;
            source.picture = None;
        }
    }

    /// Look whether the files that failed or that are shown changed. Asked
    /// about once a second.
    pub fn look(&mut self) {
        if self
            .failed
            .is_some_and(|failed| failed != self.model.stamp())
        {
            self.failed = None;
        }
        let picture = stamp(&self.picture_file());
        if picture != self.picture {
            self.picture = picture;
            for source in self.sources.values_mut().flatten() {
                source.picture = None;
            }
        }
    }

    /// What the user has to know, since the last time.
    pub fn notices(&mut self) -> Vec<Notice> {
        std::mem::take(&mut self.notices)
    }

    /// Whether the thread of the model runs.
    #[must_use]
    pub const fn works(&self) -> bool {
        self.worker.is_some()
    }

    /// `source` is not filtered any more. The model goes with the last one.
    pub fn end(&mut self, source: u32) {
        self.sources.remove(&source);
        if self.sources.is_empty() {
            self.worker = None;
            self.scratch = Scratch::default();
            spare::clear();
        } else if let Some(worker) = &self.worker {
            worker.end(source);
        }
    }

    /// Give `rgba`, a picture of `source` at `time_us`, its new background.
    pub fn filter(&mut self, id: u32, time_us: u64, size: (usize, usize), rgba: &mut [u8]) -> Done {
        if self.failed.is_some() {
            return Done::Untouched;
        }
        let settings = &self.settings;
        let count = u32::try_from(self.sources.len()).unwrap_or(u32::MAX).max(1);
        let mut source = match self.sources.entry(id).or_default().take() {
            Some(source) if source.size == size => source,
            // The numbers go on: an answer still to come is of the old size.
            Some(source) => Source::new(size, source.number + 1),
            None => Source::new(size, 0),
        };
        let worker = self
            .worker
            .get_or_insert_with(|| Worker::start(Arc::clone(&self.model)));
        let long = settings.mode.long_side().max(settings.inference_size);
        // In the memory of a small picture that the model is done with.
        let to = fitted(size, long);
        if source.given.is_none() && source.spares.is_empty() {
            // All of them at once: the thread of the model may hold several
            // when it is late, and none is asked for after the first picture.
            let spare = || Rgb {
                width: 0,
                height: 0,
                data: Vec::with_capacity(to.0 * to.1 * 3),
            };
            source.spares.extend((0..SPARES).map(|_| Arc::new(spare())));
        }
        let free = source
            .spares
            .iter()
            .position(|spare| Arc::strong_count(spare) == 1);
        let mut small = free.map_or_else(Arc::default, |at| source.spares.swap_remove(at));
        if let Some(made) = Arc::get_mut(&mut small) {
            source.shrinker.shrink(rgba, size, to, made);
        }

        let given = source.given.as_deref();
        let changed = given.map_or(Change::Cut, |given| change(given, &small));
        let paused = time_us.saturating_sub(source.seen_at) > PAUSE_US;
        source.seen_at = time_us;
        // The more the model costs, the less often it is asked.
        let rested = source.took * (settings.mode.rest() + 1) * count;
        let interval = settings.mode.interval_us() * 9 / 10;
        let interval = interval.max(u64::try_from(rested.as_micros()).unwrap_or(u64::MAX));
        let due = time_us.saturating_sub(source.given_at) >= interval;
        let wanted = source.again || !source.settled || changed != Change::None;
        let urgent = changed == Change::Cut || (paused && wanted);
        let give = urgent || (due && wanted);
        if give {
            source.number += 1;
            let old = source.given.replace(Arc::clone(&small));
            source
                .spares
                .extend(old.filter(|_| source.spares.len() < SPARES));
            source.given_at = time_us;
            source.again = false;
            let job = Job {
                number: source.number,
                picture: Arc::clone(&small),
                time_us,
                long: match settings.inference_size {
                    0 => settings.mode.long_side(),
                    size => size,
                },
                smoothing: settings.smoothing,
                edges: settings.edges,
                fresh: changed == Change::Cut,
            };
            worker.give(id, job);
            if changed == Change::Cut {
                source.since = source.number;
                source.matte = None;
            }
            if urgent {
                let (left, since) = self.patience;
                // Time comes back four times slower than it goes: other
                // sources, and the heartbeat, wait behind this one.
                let left = (left + since.elapsed() / 4).min(PATIENCE);
                let began = Instant::now();
                worker.wait(id, source.number, left);
                self.patience = (left.saturating_sub(began.elapsed()), Instant::now());
            }
        }
        let answer = worker.take(id);
        let failed = worker.failed();
        if let Some(why) = failed {
            self.fail(why);
            return Done::Untouched;
        }
        let shape = (small.width, small.height);
        let fits = |matte: &Matte| (matte.width, matte.height) == shape;
        let answer = answer.filter(|answer| fits(&answer.matte) && answer.number >= source.since);
        if let Some(answer) = answer {
            source.settled = answer.settled;
            source.took = answer.took;
            if let Some((_, old)) = source.matte.replace((answer.number, answer.matte)) {
                worker.recycle(old);
            }
        }
        self.draw(&mut source, &small, rgba);
        let done = match source.matte {
            Some(_) => Done::Filtered,
            None => Done::Covered,
        };
        if !give && source.spares.len() < SPARES {
            source.spares.push(small);
        }
        if let Some(place) = self.sources.get_mut(&id) {
            *place = Some(source);
        }
        done
    }

    /// Draw the picture, whose small one is `small`, over what is chosen.
    fn draw(&mut self, source: &mut Source, small: &Rgb, rgba: &mut [u8]) {
        // Without a mask yet, the room is not shown for a moment.
        let (number, matte) = match &source.matte {
            Some((number, matte)) => (*number, matte.as_ref()),
            None => (0, &self.nothing),
        };
        let scratch = &mut self.scratch;
        let size = source.size;
        let color = Back::Color(self.settings.color);
        match self.settings.background {
            Background::Transparent => {
                compose_with(rgba, size, matte, &self.curve, Back::Nothing, scratch);
            }
            Background::Color => compose_with(rgba, size, matte, &self.curve, color, scratch),
            Background::Picture => {
                if source.picture.is_none() {
                    // An empty one stands for the one that cannot be read:
                    // it is not tried again at each picture.
                    source.picture = Some(self.read_picture(size).unwrap_or_else(|notice| {
                        self.notices.push(notice);
                        Vec::new()
                    }));
                }
                let back = match source.picture.as_deref() {
                    Some([]) | None => color,
                    Some(picture) => Back::Picture(picture),
                };
                compose_with(rgba, size, matte, &self.curve, back, &mut self.scratch);
            }
            Background::Blur => {
                let key = (source.number, number);
                let room = match source.room.take() {
                    // The room is out of focus: it is worked out again with
                    // each picture the model is given and each new mask, not
                    // with each picture.
                    Some((of, room)) if of == key => room,
                    old => {
                        let luma = small.luma();
                        let old = old.map(|(_, room)| room);
                        let blur = self.settings.blur;
                        let room = blurred_with(small, &luma, matte, blur, scratch, old);
                        spare::give(luma);
                        room
                    }
                };
                compose_with(
                    rgba,
                    size,
                    matte,
                    &self.curve,
                    Back::Blurred(&room),
                    scratch,
                );
                source.room = Some((key, room));
            }
        }
    }

    /// The model cannot be used: everything is shown as it is, until its
    /// files change.
    fn fail(&mut self, why: NoModel) {
        self.failed = Some(self.model.stamp());
        self.worker = None;
        self.sources.clear();
        self.notices.push(Notice::NoModel(why));
    }

    fn picture_file(&self) -> PathBuf {
        self.folder.join(&self.settings.picture)
    }

    fn read_picture(&self, size: (usize, usize)) -> Result<Vec<u8>, Notice> {
        if self.settings.picture.is_empty() {
            return Err(Notice::NoPicture);
        }
        background(&self.picture_file(), size).map_err(Notice::BadPicture)
    }
}
