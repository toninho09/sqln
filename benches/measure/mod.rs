//! The harness of the report benches: the run rules, the table, and the `Bench` that a
//! report fills. `hot_paths.rs` and `kafka_filter.rs` load it with `mod measure;`.
//!
//! Each bench uses a part of this module, so an item without a use in one bench is not
//! an error here.
#![allow(dead_code)]

use std::hint::black_box;
use std::time::{Duration, Instant};

/// The time that one key can take, with its frame.
pub(crate) const TARGET: Duration = Duration::from_millis(50);
const MIN_RUNS: usize = 3;
const MAX_RUNS: usize = 30;
/// A measure adds runs until this time ends.
const MEASURE_TIME: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(crate) struct Bench {
    filter: Option<String>,
    /// The steps above the target, with their median.
    over: Vec<(String, Duration)>,
}

/// Prints one line of the table: a measure, its runs, its min, median, and max, and a note.
fn print_line(
    name: impl std::fmt::Display,
    runs: impl std::fmt::Display,
    min: impl std::fmt::Display,
    median: impl std::fmt::Display,
    max: impl std::fmt::Display,
    note: impl std::fmt::Display,
) {
    println!("{name:<64} {runs:>4} {min:>9} {median:>9} {max:>9}  {note}");
}

/// Prints the header of the table.
pub(crate) fn print_header() {
    print_line("measure", "runs", "min", "median", "max", "note");
}

/// Returns the sorted times of a work, with a new state before each run.
///
/// One run before the measure warms the lazy state up: caches, the first
/// frame, the allocator. Its time is dropped, so `worst` is a steady-state
/// value and not the cost of the first run.
fn times<S, T>(mut prepare: impl FnMut() -> S, mut work: impl FnMut(&mut S) -> T) -> Vec<Duration> {
    black_box(work(&mut prepare()));
    let started = Instant::now();
    let mut times = Vec::new();
    while times.len() < MIN_RUNS || (times.len() < MAX_RUNS && started.elapsed() < MEASURE_TIME) {
        let mut state = prepare();
        let run = Instant::now();
        let output = work(&mut state);
        times.push(run.elapsed());
        black_box(output);
    }
    times.sort();
    times
}

fn median(times: &[Duration]) -> Duration {
    times[times.len() / 2]
}

fn print_row(name: &str, times: &[Duration], note: &str) {
    let (best, middle, worst) = (times[0], median(times), times[times.len() - 1]);
    print_line(
        name,
        times.len(),
        format!("{best:.1?}"),
        format!("{middle:.1?}"),
        format!("{worst:.1?}"),
        note,
    );
}

impl Bench {
    /// A report that keeps only the measures whose name holds the first argument without
    /// a dash. `cargo bench` adds `--bench`, so that argument is the name filter.
    pub(crate) fn from_args() -> Self {
        let filter = std::env::args().skip(1).find(|arg| !arg.starts_with('-'));
        Self {
            filter,
            over: Vec::new(),
        }
    }

    /// The steps over the target, to sort and print after the table.
    pub(crate) fn over(&mut self) -> &mut Vec<(String, Duration)> {
        &mut self.over
    }

    fn skips(&self, name: &str) -> bool {
        let filter = self.filter.as_deref();
        filter.is_some_and(|part| !name.contains(part))
    }

    fn report_step(&mut self, name: &str, times: &[Duration]) {
        let over = median(times) > TARGET;
        print_row(name, times, if over { "OVER" } else { "" });
        if over {
            self.over.push((name.to_owned(), median(times)));
        }
    }

    /// Measures interface work that needs a new state before each run.
    pub(crate) fn step<S, T>(
        &mut self,
        name: &str,
        prepare: impl FnMut() -> S,
        work: impl FnMut(&mut S) -> T,
    ) {
        if !self.skips(name) {
            self.report_step(name, &times(prepare, work));
        }
    }

    /// Measures interface work that can repeat on one state.
    pub(crate) fn key<S, T>(
        &mut self,
        name: &str,
        prepare: impl FnOnce() -> S,
        mut work: impl FnMut(&mut S) -> T,
    ) {
        if !self.skips(name) {
            let mut state = prepare();
            self.report_step(name, &times(|| (), |()| work(&mut state)));
        }
    }

    /// Measures work out of the interface thread. `amount` counts `unit` in one run.
    pub(crate) fn rate<S, T>(
        &mut self,
        name: &str,
        (amount, unit): (usize, &str),
        prepare: impl FnMut() -> S,
        work: impl FnMut(&mut S) -> T,
    ) {
        if !self.skips(name) {
            let times = times(prepare, work);
            let rate = scaled(amount as f64 / median(&times).as_secs_f64());
            print_row(name, &times, &format!("{rate} {unit}/s"));
        }
    }
}

fn scaled(rate: f64) -> String {
    match rate {
        rate if rate >= 1e9 => format!("{:.1} G", rate / 1e9),
        rate if rate >= 1e6 => format!("{:.1} M", rate / 1e6),
        rate if rate >= 1e3 => format!("{:.1} k", rate / 1e3),
        rate => format!("{rate:.0}"),
    }
}
