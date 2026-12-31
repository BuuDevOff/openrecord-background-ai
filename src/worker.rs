//! The one thread that runs the model, for every source.
//!
//! It starts with the first source and loads the model itself, so that
//! nothing else waits for it. Each source has room for one picture: a newer
//! one takes its place, and the thread always works on the newest. It ends,
//! and the model goes with it, once no source is left ([`Worker`] dropped).

use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::model::{ModelSource, NoModel, Segmenter};
use crate::refine::Matte;
use crate::small::{stretched, Rgb};
use crate::spare::give;
use crate::steady::Steady;

/// A picture to find the person in.
#[derive(Debug, Clone)]
pub struct Job {
    /// Grows with each one of a source.
    pub number: u64,
    pub picture: Arc<Rgb>,
    /// When it was, in microseconds.
    pub time_us: u64,
    /// The long side of what a model of any size is given.
    pub long: usize,
    /// 0 to 1.
    pub smoothing: f32,
    /// Whether the mask is fitted to the edges of the picture.
    pub edges: bool,
    /// Nothing before it counts: it shows something else.
    pub fresh: bool,
}

/// What came of a job.
#[derive(Debug, Clone)]
pub struct Answer {
    /// The job's.
    pub number: u64,
    pub matte: Arc<Matte>,
    /// The same picture again would give the same mask.
    pub settled: bool,
    /// How long the thread worked on it.
    pub took: Duration,
}

/// The two places of a source.
#[derive(Debug, Default)]
struct Place {
    job: Option<Job>,
    answer: Option<Answer>,
}

#[derive(Default)]
struct State {
    places: BTreeMap<u32, Place>,
    failed: Option<NoModel>,
    stop: bool,
    /// A matte a source does not show any more, for the thread to use again.
    spare: Option<Arc<Matte>>,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    /// There is a job, or an end.
    work: Condvar,
    /// There is an answer, or a failure.
    done: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn fail(&self, why: NoModel) {
        self.lock().failed = Some(why);
        self.done.notify_all();
    }
}

/// The thread, as the rest of the plugin sees it. Dropping it ends it once
/// the picture it works on is done; nothing waits for that.
pub struct Worker {
    shared: Arc<Shared>,
}

impl Worker {
    /// Start it.
    #[must_use]
    pub fn start(model: Arc<dyn ModelSource>) -> Self {
        let shared = Arc::new(Shared::default());
        let own = Arc::clone(&shared);
        let started = thread::Builder::new().name("model".into()).spawn(move || {
            let worked = catch_unwind(AssertUnwindSafe(|| work(&own, model.as_ref())));
            match worked {
                Ok(Ok(())) => {}
                Ok(Err(why)) => own.fail(why),
                Err(_) => own.fail(NoModel::Unusable("the engine stopped".into())),
            }
        });
        if let Err(error) = started {
            shared.fail(NoModel::Unusable(error.to_string()));
        }
        Self { shared }
    }

    /// Hand over a picture of `source`, in place of one not begun yet.
    pub fn give(&self, source: u32, mut job: Job) {
        let mut state = self.shared.lock();
        let place = state.places.entry(source).or_default();
        job.fresh |= place.job.as_ref().is_some_and(|waiting| waiting.fresh);
        place.job = Some(job);
        self.shared.work.notify_one();
    }

    /// The answer that came since the last time.
    #[must_use]
    pub fn take(&self, source: u32) -> Option<Answer> {
        self.shared.lock().places.get_mut(&source)?.answer.take()
    }

    /// Wait until the job `number` of `source`, or a later one, is done or
    /// the model failed, `patience` at most.
    pub fn wait(&self, source: u32, number: u64, patience: Duration) {
        let waits = |state: &mut State| {
            let place = state.places.get(&source);
            let answer = place.and_then(|place| place.answer.as_ref());
            state.failed.is_none() && answer.is_none_or(|answer| answer.number < number)
        };
        let state = self.shared.lock();
        drop(self.shared.done.wait_timeout_while(state, patience, waits));
    }

    /// Hand back a matte that is not shown any more: its memory serves the
    /// next one.
    pub fn recycle(&self, matte: Arc<Matte>) {
        self.shared.lock().spare = Some(matte);
    }

    /// Why the thread ended by itself.
    #[must_use]
    pub fn failed(&self) -> Option<NoModel> {
        self.shared.lock().failed.clone()
    }

    /// Forget `source`.
    pub fn end(&self, source: u32) {
        self.shared.lock().places.remove(&source);
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.shared.lock().stop = true;
        self.shared.work.notify_all();
    }
}

fn work(shared: &Shared, model: &dyn ModelSource) -> Result<(), NoModel> {
    let mut segmenter = model.load()?;
    let mut steadied: BTreeMap<u32, Steady> = BTreeMap::new();
    let mut kept = Kept::default();
    let mut last = 0;
    loop {
        let (source, job) = {
            let mut state = shared.lock();
            loop {
                if state.stop {
                    return Ok(());
                }
                if let Some(next) = next(&mut state.places, last) {
                    steadied.retain(|source, _| state.places.contains_key(source));
                    break next;
                }
                state = shared
                    .work
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        last = source;
        let steady = steadied.entry(source).or_default();
        let answer =
            answer(segmenter.as_mut(), steady, &job, &mut kept).map_err(NoModel::Unusable)?;
        // A source that ended meanwhile has no place any more.
        let unseen = match shared.lock().places.get_mut(&source) {
            Some(place) => place.answer.replace(answer),
            None => Some(answer),
        };
        // An answer nobody took, or a matte given back: its memory is used again.
        let back = shared.lock().spare.take();
        for matte in [unseen.map(|answer| answer.matte), back]
            .into_iter()
            .flatten()
        {
            if let Ok(matte) = Arc::try_unwrap(matte) {
                kept.matte = Some(matte);
            }
        }
        shared.done.notify_all();
    }
}

/// The job of the source after `last`, each in turn.
fn next(places: &mut BTreeMap<u32, Place>, last: u32) -> Option<(u32, Job)> {
    let waiting = |(source, place): (&u32, &Place)| place.job.is_some().then_some(*source);
    let after = places.range(last.saturating_add(1)..).find_map(waiting);
    let source = after.or_else(|| places.iter().find_map(waiting))?;
    let job = places.get_mut(&source)?.job.take()?;
    Some((source, job))
}

/// What the thread keeps from one picture to the next.
#[derive(Default)]
struct Kept {
    /// The picture at the size the model takes.
    input: Rgb,
    /// A matte that no source shows any more.
    matte: Option<Matte>,
}

/// From a picture to a mask fitted to it.
fn answer(
    segmenter: &mut dyn Segmenter,
    steady: &mut Steady,
    job: &Job,
    kept: &mut Kept,
) -> Result<Answer, String> {
    let began = Instant::now();
    let size = (job.picture.width, job.picture.height);
    let input = segmenter.input_size(size, job.long);
    let said = if input == size {
        segmenter.segment(&job.picture)?
    } else {
        job.picture.resize_into(input, &mut kept.input);
        segmenter.segment(&kept.input)?
    };
    let mut mask = stretched(&said.data, (said.width, said.height), size);
    let luma = job.picture.luma();
    if job.fresh {
        *steady = Steady::default();
    }
    let settled = steady.take(&mut mask, &luma, size, job.time_us, job.smoothing);
    let coarse = size
        .0
        .div_ceil(said.width)
        .max(size.1.div_ceil(said.height));
    let recycled = kept.matte.take();
    let matte = Matte::fitted_in(&mask, &job.picture, &luma, coarse, job.edges, recycled);
    give(mask);
    give(luma);
    give(said.data);
    Ok(Answer {
        number: job.number,
        matte: Arc::new(matte),
        settled,
        took: began.elapsed(),
    })
}
