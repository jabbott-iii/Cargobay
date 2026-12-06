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

//! Checks how a cost grows with its input, by timing the same work on a
//! small and a large input in one run and comparing the two times
//! (ADR-0081).
//!
//! A test that times work against a fixed limit fails whenever the machine
//! is busy enough: other processes slow the work, and the limit cannot
//! tell that from a slower algorithm. A ratio can. Load slows both inputs
//! alike, because [`check_ratio`] times them in turn, moments apart, and
//! keeps the shortest time of each over [`ROUNDS`] rounds: load only ever
//! adds time, so the shortest is the closest to the work's own cost.
//!
//! The limit says how the cost may grow. For work that should take linear
//! time, ten times the input takes about ten times as long, and a
//! quadratic algorithm about a hundred times; for work that should read
//! only a bounded part of its input, the ratio stays near 1 however large
//! the input grows. A limit between the two, with room for noise on both
//! sides, catches the slower algorithm on any machine, however fast or
//! busy. It does not catch work that gets slower by the same factor at
//! every size: the benchmarks in `bench/` measure that.
//!
//! ```
//! use cargobay_core::testing::cost::check_ratio;
//!
//! let small: Vec<u64> = (0..100_000).collect();
//! let large: Vec<u64> = (0..1_000_000).collect();
//! // A sum takes linear time: about 10 times as long for 10 times the
//! // input, and far under 30.
//! let ratio = check_ratio(
//!     "sum",
//!     30.0,
//!     || small.iter().sum::<u64>(),
//!     || large.iter().sum::<u64>(),
//! );
//! assert!(ratio < 30.0);
//! ```

use std::hint::black_box;
use std::time::{Duration, Instant};

/// How many times [`check_ratio`] times each input.
pub const ROUNDS: usize = 5;

/// Checks that `large` takes less than `limit` times as long as `small`,
/// and returns how many times as long it took.
///
/// It times `small`, then `large`, [`ROUNDS`] times, and compares the
/// shortest time of each. What each returns is passed through
/// [`black_box`], so the compiler cannot skip the work, and is dropped
/// after its time is taken. `name` names the work in the failure message.
///
/// Give `small` enough work to take at least a millisecond or so: a time
/// far shorter than the scheduler's noise makes a poor yardstick.
///
/// # Panics
///
/// - If the large input's shortest time is `limit` times the small
///   input's or more, with both times and their ratio.
/// - If the small input's shortest time is zero, which no ratio can be
///   taken against.
/// - If `small` or `large` panics.
pub fn check_ratio<S, L>(
    name: &str,
    limit: f64,
    mut small: impl FnMut() -> S,
    mut large: impl FnMut() -> L,
) -> f64 {
    let best = best_times(ROUNDS, |input| match input {
        Input::Small => time(&mut small),
        Input::Large => time(&mut large),
    });
    judge(name, limit, best).unwrap_or_else(|message| panic!("{message}"))
}

/// The two inputs, in the order a round times them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Input {
    Small,
    Large,
}

/// How long `work` took, its result dropped only after the time is taken.
fn time<T>(work: &mut impl FnMut() -> T) -> Duration {
    let started = Instant::now();
    let result = black_box(work());
    let took = started.elapsed();
    drop(result);
    took
}

/// The shortest time of the small and of the large input over `rounds`
/// rounds, each of which times the small input, then the large.
fn best_times(rounds: usize, mut time: impl FnMut(Input) -> Duration) -> (Duration, Duration) {
    let mut best = (Duration::MAX, Duration::MAX);
    for _ in 0..rounds {
        best.0 = best.0.min(time(Input::Small));
        best.1 = best.1.min(time(Input::Large));
    }
    best
}

/// The ratio of the large input's time to the small one's, if it is under
/// `limit`; else the failure message.
fn judge(name: &str, limit: f64, (small, large): (Duration, Duration)) -> Result<f64, String> {
    if small.is_zero() {
        return Err(format!(
            "cost of `{name}`: the small input took no measurable time, so no ratio \
             can be taken; give it more work"
        ));
    }
    let ratio = large.as_secs_f64() / small.as_secs_f64();
    if ratio < limit {
        Ok(ratio)
    } else {
        Err(format!(
            "cost of `{name}`: the large input took {large:?}, {ratio:.1} times the \
             small input's {small:?} (the shortest of {ROUNDS} rounds each), not under {limit}"
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::thread::sleep;

    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn each_round_times_the_small_input_then_the_large() {
        let mut order = Vec::new();
        best_times(3, |input| {
            order.push(input);
            ms(1)
        });
        use Input::{Large, Small};
        assert_eq!(order, [Small, Large, Small, Large, Small, Large]);
    }

    #[test]
    fn the_shortest_time_of_each_input_is_kept() {
        let small = RefCell::new(vec![ms(5), ms(3), ms(4), ms(9), ms(3)].into_iter());
        let large = RefCell::new(vec![ms(50), ms(41), ms(31), ms(90), ms(35)].into_iter());
        let best = best_times(5, |input| {
            let times = match input {
                Input::Small => &small,
                Input::Large => &large,
            };
            times.borrow_mut().next().expect("a time for each round")
        });
        assert_eq!(best, (ms(3), ms(31)));
    }

    #[test]
    fn a_ratio_under_the_limit_passes_with_its_value() {
        assert_eq!(judge("x", 30.0, (ms(10), ms(250))), Ok(25.0));
        assert_eq!(judge("x", 10.0, (ms(40), ms(30))), Ok(0.75));
    }

    #[test]
    fn a_ratio_at_or_over_the_limit_fails_with_both_times() {
        assert_eq!(
            judge("parse", 30.0, (ms(10), ms(300))),
            Err(
                "cost of `parse`: the large input took 300ms, 30.0 times the small \
                 input's 10ms (the shortest of 5 rounds each), not under 30"
                    .to_string()
            )
        );
        assert_eq!(
            judge("cut", 10.0, (ms(4), ms(2_000))),
            Err(
                "cost of `cut`: the large input took 2s, 500.0 times the small \
                 input's 4ms (the shortest of 5 rounds each), not under 10"
                    .to_string()
            )
        );
    }

    #[test]
    fn a_small_input_that_takes_no_time_fails() {
        assert_eq!(
            judge("empty", 30.0, (Duration::ZERO, Duration::ZERO)),
            Err(
                "cost of `empty`: the small input took no measurable time, so no ratio \
                 can be taken; give it more work"
                    .to_string()
            )
        );
    }

    #[test]
    fn check_ratio_runs_each_input_once_a_round() {
        let (mut smalls, mut larges) = (0, 0);
        // Both sleep as long, so the ratio is about 1, far under 1,000.
        let ratio = check_ratio(
            "sleep",
            1_000.0,
            || {
                smalls += 1;
                sleep(ms(1));
            },
            || {
                larges += 1;
                sleep(ms(1));
            },
        );
        assert_eq!((smalls, larges), (ROUNDS, ROUNDS));
        assert!(ratio > 0.0 && ratio < 1_000.0, "{ratio}");
    }

    #[test]
    #[should_panic(expected = "cost of `sleep`: the large input took ")]
    fn check_ratio_panics_with_the_verdict() {
        // No ratio is under 0, so this fails whatever the times are.
        check_ratio("sleep", 0.0, || sleep(ms(1)), || sleep(ms(1)));
    }
}
