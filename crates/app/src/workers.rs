// Copyright 2026 Joseph Anthony Abbott III
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! The worker threads that run the binary's [`Job`]s (M4.3, ADR-0082,
//! ADR-0012).
//!
//! [`Workers::start`] starts [`count`] plain `std` threads, which take
//! jobs from one channel, run each, and send what it did back on another,
//! then wake the main loop's wait; a search also sends each file's
//! matches as it finds them, waking the loop for each (M4.4). A job that
//! panics sends [`Done::Panicked`] instead, with its kind, and the worker
//! goes on.
//!
//! Both channels are unbounded, and that is deliberate: a bounded one would
//! make the main thread wait when it is full, which it never does
//! (`AGENTS.md` rule 6). Each job comes from something the user did, or
//! from a folder read the explorer asked for, so what is queued stays
//! within what the user asks for, and a search hands on at most
//! `workspace::search::MAX_MATCHES` matches, each file's with at least one;
//! the main loop takes at most [`MAX_RESULTS_PER_TURN`] results a turn.
//!
//! The threads are not joined: when [`Workers`] is dropped, its end of the
//! job channel closes, and each thread ends once its job, if it has one,
//! is done. Joining would make closing Cargobay wait on a load or a save of
//! any length; the main loop waits for saves for a bounded time instead
//! (`app`'s shutdown), and a job still running then ends with the process.

use std::io;
use std::num::NonZero;
use std::ops::ControlFlow;
use std::panic::{self, AssertUnwindSafe};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use cargobay_core::log::error;

use crate::jobs::{Done, Job};

/// The most workers [`count`] gives.
pub(crate) const MAX_WORKERS: usize = 4;

/// The most results the main loop takes in one turn: it draws between
/// turns, so a burst of results does not hold up a frame (ADR-0082).
pub(crate) const MAX_RESULTS_PER_TURN: usize = 64;

/// What a worker calls after it sends a result: the main loop's waker.
pub(crate) type Wake = Arc<dyn Fn() + Send + Sync>;

/// What a worker does with a job: [`Job::run_with`], but for tests.
type Run = fn(Job, &mut dyn FnMut(Done) -> ControlFlow<()>) -> Done;

/// How many workers to start: one fewer than the processors the system
/// reports, from 1 to [`MAX_WORKERS`], leaving one for the main thread.
pub(crate) fn count() -> usize {
    workers_for(thread::available_parallelism().map_or(1, NonZero::get))
}

/// The workers for `cores` processors.
fn workers_for(cores: usize) -> usize {
    cores.saturating_sub(1).clamp(1, MAX_WORKERS)
}

/// The worker threads, and the two channels to and from them.
#[derive(Debug)]
pub(crate) struct Workers {
    jobs: Sender<Job>,
    results: Receiver<Done>,
    started: usize,
}

impl Workers {
    /// Starts `count` workers (at least one), each calling `wake` after it
    /// sends a result.
    ///
    /// # Errors
    ///
    /// The system's error if not even one thread could be started. If some
    /// could, the rest are not, and the error is logged.
    pub(crate) fn start(count: usize, wake: &Wake) -> io::Result<Self> {
        Self::start_with(count, wake, Job::run_with)
    }

    /// As [`start`](Self::start), each worker running each job with `run`.
    fn start_with(count: usize, wake: &Wake, run: Run) -> io::Result<Self> {
        let (jobs, queue) = mpsc::channel::<Job>();
        let (done, results) = mpsc::channel::<Done>();
        let queue = Arc::new(Mutex::new(queue));
        let mut started = 0;
        for n in 0..count.max(1) {
            let (queue, done, wake) = (Arc::clone(&queue), done.clone(), Arc::clone(wake));
            let spawned = thread::Builder::new()
                .name(format!("cargobay-worker-{n}"))
                .spawn(move || work(&queue, &done, &*wake, run));
            match spawned {
                // Not joined: the module documentation says why.
                Ok(_detached) => started += 1,
                Err(err) if started == 0 => return Err(err),
                Err(err) => {
                    error!("only {started} of {count} workers started: {err}");
                    break;
                }
            }
        }
        Ok(Self {
            jobs,
            results,
            started,
        })
    }

    /// How many workers were started.
    pub(crate) const fn started(&self) -> usize {
        self.started
    }

    /// Queues `job` for the next free worker. It never waits.
    pub(crate) fn send(&self, job: Job) {
        let kind = job.kind();
        if self.jobs.send(job).is_err() {
            // Every worker has ended, which only a bug can do.
            error!("a {kind} was not run: no worker is left");
        }
    }

    /// A result, if one is waiting. It never waits. With every worker
    /// ended, which [`send`](Self::send) logs, there is none.
    pub(crate) fn try_recv(&self) -> Option<Done> {
        self.results.try_recv().ok()
    }
}

/// A worker's loop: takes a job, runs it with `run`, sends what it did and
/// wakes the main loop, until the job channel or the result channel
/// closes.
fn work(
    queue: &Mutex<Receiver<Job>>,
    done: &Sender<Done>,
    wake: &(dyn Fn() + Send + Sync),
    run: Run,
) {
    loop {
        // The lock is held only while waiting for a job, so the other
        // workers wait on the lock instead of the channel. A worker that
        // panicked holding it never does, as running happens after; a
        // poisoned lock still guards a whole receiver.
        let job = queue.lock().unwrap_or_else(PoisonError::into_inner).recv();
        let Ok(job) = job else {
            return;
        };
        let kind = job.kind();
        // What a search hands on goes back at once; once the main loop is
        // gone, the search stops.
        let mut partial = |found: Done| {
            if done.send(found).is_err() {
                return ControlFlow::Break(());
            }
            wake();
            ControlFlow::Continue(())
        };
        let result = panic::catch_unwind(AssertUnwindSafe(|| run(job, &mut partial)));
        let result = result.unwrap_or_else(|_| {
            error!("a {kind} panicked, which is a bug; what it did is lost");
            Done::Panicked(kind)
        });
        if done.send(result).is_err() {
            return;
        }
        wake();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use cargobay_workspace::session::Session;

    use super::*;
    use crate::jobs::{Kind, OpenFolder, SessionJob};
    use crate::testing::Scratch;

    /// Waits up to 10 s for `n` results.
    fn results(workers: &Workers, n: usize) -> Vec<Done> {
        let end = Instant::now() + Duration::from_secs(10);
        let mut got = Vec::new();
        while got.len() < n && Instant::now() < end {
            match workers.try_recv() {
                Some(done) => got.push(done),
                None => thread::sleep(Duration::from_millis(1)),
            }
        }
        got
    }

    #[test]
    fn one_worker_is_left_for_the_main_thread_and_at_most_four_run() {
        assert_eq!(workers_for(0), 1);
        assert_eq!(workers_for(1), 1);
        assert_eq!(workers_for(2), 1);
        assert_eq!(workers_for(3), 2);
        assert_eq!(workers_for(5), 4);
        assert_eq!(workers_for(64), MAX_WORKERS);
        assert!((1..=MAX_WORKERS).contains(&count()));
    }

    #[test]
    fn each_job_s_result_comes_back_and_wakes_the_loop() {
        let woken = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&woken);
        let wake: Wake = Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        let workers = Workers::start(3, &wake).expect("threads start");
        assert_eq!(workers.started(), 3);
        let scratch = Scratch::new("workers");
        for _ in 0..5 {
            workers.send(Job::OpenFolder(OpenFolder {
                path: scratch.project(),
                data_dir: None,
                home: None,
            }));
        }
        let got = results(&workers, 5);
        assert_eq!(got.len(), 5);
        for done in got {
            let Done::Folder(done) = done else {
                panic!("{done:?}")
            };
            assert!(done.result.is_ok());
        }
        assert_eq!(woken.load(Ordering::SeqCst), 5, "one wake a result");
        assert!(workers.try_recv().is_none());
    }

    /// Runs `job`, but panics on a folder open of a path that ends in
    /// `panics`.
    fn panicky(job: Job, partial: &mut dyn FnMut(Done) -> ControlFlow<()>) -> Done {
        match job {
            Job::OpenFolder(ref open) if open.path.ends_with("panics") => {
                panic!("a test panic, on purpose")
            }
            job => job.run_with(partial),
        }
    }

    #[test]
    fn a_job_that_panics_sends_its_kind_and_the_worker_goes_on() {
        let woken = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&woken);
        let wake: Wake = Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        let workers = Workers::start_with(1, &wake, panicky).expect("a thread starts");
        let scratch = Scratch::new("workers-panic");
        for path in [scratch.project().join("panics"), scratch.project()] {
            workers.send(Job::OpenFolder(OpenFolder {
                path,
                data_dir: None,
                home: None,
            }));
        }
        let got = results(&workers, 2);
        assert!(
            matches!(got[0], Done::Panicked(Kind::OpenFolder)),
            "{got:?}"
        );
        assert!(
            matches!(&got[1], Done::Folder(done) if done.result.is_ok()),
            "{got:?}"
        );
        assert_eq!(
            woken.load(Ordering::SeqCst),
            2,
            "a panic wakes the loop too"
        );
    }

    #[test]
    fn a_failing_job_is_a_result_not_a_panic() {
        let wake: Wake = Arc::new(|| {});
        let workers = Workers::start(1, &wake).expect("a thread starts");
        let scratch = Scratch::new("workers-fail");
        let folder = cargobay_workspace::folder::Folder::open(scratch.project()).unwrap();
        // A data folder that is a file: the session cannot be saved there.
        let file = scratch.data().join("file");
        std::fs::write(&file, "").unwrap();
        workers.send(Job::SaveSession(Box::new(SessionJob {
            session: Session::new(&folder),
            data_dir: file,
        })));
        let got = results(&workers, 1);
        assert!(matches!(got[..], [Done::SessionSaved(Err(_))]), "{got:?}");
    }

    #[test]
    fn dropping_the_workers_ends_their_threads_quietly() {
        let wake: Wake = Arc::new(|| {});
        let workers = Workers::start(2, &wake).expect("threads start");
        drop(workers);
    }

    #[test]
    fn a_search_sends_each_file_s_matches_as_it_goes_and_wakes_the_loop_for_each() {
        let woken = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&woken);
        let wake: Wake = Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        let workers = Workers::start(1, &wake).expect("a thread starts");
        let scratch = Scratch::new("workers-search");
        let project = scratch.project();
        for name in ["a.txt", "b.txt", "c.txt"] {
            std::fs::write(project.join(name), "cat\n").unwrap();
        }
        let folder = cargobay_workspace::folder::Folder::open(&project).unwrap();
        let pattern = cargobay_workspace::search::Query::new("cat")
            .compile()
            .unwrap();
        let job = cargobay_workspace::search::ProjectSearch::new().start(
            &folder,
            pattern,
            &cargobay_workspace::buffers::Buffers::new(),
        );
        workers.send(Job::Search(job));
        let got = results(&workers, 4);
        assert_eq!(got.len(), 4, "{got:?}");
        assert!(
            got[..3]
                .iter()
                .all(|done| matches!(done, Done::SearchFound(_))),
            "{got:?}"
        );
        assert!(matches!(got[3], Done::Searched(_)), "{got:?}");
        assert_eq!(woken.load(Ordering::SeqCst), 4, "one wake a result");
    }
}
