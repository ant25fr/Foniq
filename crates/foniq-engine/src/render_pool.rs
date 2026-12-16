//! Threads that render track chains beside the audio thread.
//!
//! The audio thread hands out a numbered list of jobs, works on them itself,
//! and waits until all are done; the workers wake, take jobs, and park
//! again. Handing out and taking jobs is one atomic counter that carries the
//! run it belongs to, so a worker late from an earlier run can never take a
//! job of the next: nothing locks, nothing allocates, and a run ends only
//! when every job it handed out is done.
//!
//! A job that panics still counts as done, so the audio thread never waits
//! forever; its chain is silent for that block.
//!
//! # Why the hand-off is sound
//! The task and deadline cells are plain memory shared with the workers, and
//! the task points into the caller's stack. Four facts keep that safe:
//! 1. *Each job is taken once.* A job is taken by a compare-and-swap on the
//!    whole `next` word (run and index), which a late worker cannot win after
//!    the word changed. Only after 2^31 runs while one worker stood still
//!    between its load and its swap could the word repeat; at one run per
//!    audio block that is over two months of a thread not being scheduled.
//! 2. *A reader sees the task it belongs to.* The caller writes task and
//!    deadline, then `count` and `done`, then publishes with a Release store
//!    on `next`; a worker reads them only after an Acquire swap that took a
//!    job of that run, so it sees those writes or later ones of the same run.
//! 3. *Nobody reads a task after its run.* `run` returns only when `done`
//!    equals `count`; a worker adds to `done` (Release) only after its task
//!    call returned, and takes no job afterwards because the index of a
//!    finished run equals `count`. The caller's next writes follow its Acquire
//!    load of `done`, so they come after every worker's last read.
//! 4. *The caller never waits on a worker that is not there.* The caller
//!    takes jobs too, so every job not taken by a worker is run by it. A
//!    taken job is counted by a guard (`Counted`) that works on unwinding
//!    too, so it ends with `done` even if something outside the task panics
//!    (a panic payload whose drop panics, say); a worker survives such a
//!    panic, and the caller waits out its own.
//!
//! The caller deliberately has no timeout: a worker that is merely slow
//! still holds the task, which lives on the caller's stack, so giving up
//! early would be a use after free. Waiting is the only sound way out.

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::{JoinHandle, Thread};

/// A job: render chain `index`.
type Task = *const (dyn Fn(usize) + Sync);

struct Shared {
    /// The run in the high 32 bits, the next job to take in the low 32.
    next: AtomicU64,
    /// Jobs in the current run.
    count: AtomicUsize,
    /// Jobs of the current run done.
    done: AtomicUsize,
    /// The current run's job, written before the run is published.
    task: UnsafeCell<Option<Task>>,
    /// When the caller's block is due, written with the task: a worker
    /// renders against the same deadline, so a device waiting on another
    /// process shares what is left of the block wherever it runs.
    deadline: UnsafeCell<Option<std::time::Instant>>,
    quit: AtomicBool,
}

// SAFETY: the task is written only by the audio thread before it publishes a run
// (Release on `next`) and read only by a worker that took a job of that run
// (Acquire on `next`); the run cannot end, nor the task change, before that
// worker reports the job done.
unsafe impl Sync for Shared {}
// SAFETY: see the `Sync` impl above; the same single-writer hand-off covers moving it.
unsafe impl Send for Shared {}

const INDEX_BITS: u32 = 32;
const INDEX_MASK: u64 = (1 << INDEX_BITS) - 1;

fn run_of(value: u64) -> u64 {
    value >> INDEX_BITS
}

fn index_of(value: u64) -> usize {
    (value & INDEX_MASK) as usize
}

impl Shared {
    /// Takes the next job of run `run`, if one is left.
    fn take(&self, run: u64) -> Option<usize> {
        let mut value = self.next.load(Ordering::Acquire);
        loop {
            if run_of(value) != run || index_of(value) >= self.count.load(Ordering::Acquire) {
                return None;
            }
            match self.next.compare_exchange_weak(
                value,
                value + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Some(index_of(value)),
                Err(seen) => value = seen,
            }
        }
    }

    /// Works on run `run` until no job is left, going on after a panic
    /// outside the task: the jobs the panic left untaken are still owed, and
    /// the caller waits for every one.
    fn work_through(&self, run: u64) {
        while std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.work(run))).is_err() {}
    }

    fn work(&self, run: u64) {
        let mut scope = None;
        while let Some(index) = self.take(run) {
            let _counted = Counted(&self.done);
            if scope.is_none() {
                // SAFETY: as the task below: written before the run was
                // published and unchanged until every job taken is done.
                if let Some(due) = unsafe { *self.deadline.get() } {
                    scope = Some(foniq_core::audio_deadline::until(due));
                }
            }
            // SAFETY: a job of `run` was taken, so the run is still open and
            // its task, published before it, is alive until `done` counts
            // this job.
            if let Some(task) = unsafe { *self.task.get() } {
                // SAFETY: same as the read above: the run is open, so its task is alive until
                // `done` counts this job.
                let task = unsafe { &*task };
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| task(index)));
            }
        }
    }
}

/// Counts a taken job as done when dropped, so a panic cannot leave it open.
struct Counted<'a>(&'a AtomicUsize);

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::Release);
    }
}

pub struct RenderPool {
    shared: Arc<Shared>,
    threads: Vec<Thread>,
    handles: Vec<JoinHandle<()>>,
    run: u64,
}

impl RenderPool {
    /// A pool of `workers` threads beside the caller, each raised to the
    /// audio priority when the system allows. `None` if no thread starts.
    pub fn new(workers: usize, sample_rate: u32) -> Option<Self> {
        let shared = Arc::new(Shared {
            next: AtomicU64::new(0),
            count: AtomicUsize::new(0),
            done: AtomicUsize::new(0),
            task: UnsafeCell::new(None),
            deadline: UnsafeCell::new(None),
            quit: AtomicBool::new(false),
        });
        let mut handles = Vec::with_capacity(workers);
        for number in 0..workers {
            let shared = Arc::clone(&shared);
            let spawned = std::thread::Builder::new()
                .name(format!("foniq-render-{number}"))
                .spawn(move || worker(shared, sample_rate));
            match spawned {
                Ok(handle) => handles.push(handle),
                Err(_) => break,
            }
        }
        if handles.is_empty() {
            return None;
        }
        let threads = handles
            .iter()
            .map(|handle| handle.thread().clone())
            .collect();
        Some(Self {
            shared,
            threads,
            handles,
            run: 0,
        })
    }

    /// The workers beside the caller.
    pub fn workers(&self) -> usize {
        self.threads.len()
    }

    /// Runs `task(0)` … `task(count - 1)`, each exactly once, on the caller
    /// and the workers; returns when all are done. Allocation-free. The
    /// module documentation gives the proof that the hand-off is sound.
    pub fn run(&mut self, count: usize, task: &(dyn Fn(usize) + Sync)) {
        if count == 0 {
            return;
        }
        // A run packs its job index in 32 bits; a longer list never happens
        // (one job per track) and is run here rather than overflow the word.
        if count == 1 || count >= INDEX_MASK as usize {
            (0..count).for_each(task);
            return;
        }
        let shared = &*self.shared;
        // Close the last run before touching its task and counts: a worker
        // still in it must not see the new count beside the old run number
        // and take a job past the old end. The closed run number has no job
        // left to take, so such a worker gives up; one that woke on it waits
        // for the run published below.
        self.run = (self.run + 1) & INDEX_MASK;
        shared
            .next
            .store((self.run << INDEX_BITS) | INDEX_MASK, Ordering::Release);
        self.run = (self.run + 1) & INDEX_MASK;
        // SAFETY: no worker reads the task until the run below is published,
        // and every reader of the last run finished before it returned.
        unsafe {
            *shared.deadline.get() = foniq_core::audio_deadline::current();
            *shared.task.get() = Some(std::mem::transmute::<
                *const (dyn Fn(usize) + Sync + '_),
                Task,
            >(task as *const _));
        }
        shared.count.store(count, Ordering::Release);
        shared.done.store(0, Ordering::Release);
        shared.next.store(self.run << INDEX_BITS, Ordering::Release);
        for thread in &self.threads {
            thread.unpark();
        }
        // A panic outside the task must not unwind past the wait below: the
        // workers still hold the task, which lives in this frame.
        shared.work_through(self.run);
        let mut spins = 0u32;
        while shared.done.load(Ordering::Acquire) < count {
            spins += 1;
            if spins < 1 << 12 {
                std::hint::spin_loop();
            } else {
                std::thread::yield_now();
            }
        }
    }
}

fn worker(shared: Arc<Shared>, sample_rate: u32) {
    // Kept alive for the thread's life: dropping it lowers the priority.
    let _priority =
        audio_thread_priority::promote_current_thread_to_real_time(512, sample_rate.max(1)).ok();
    let mut seen = 0u64;
    loop {
        if shared.quit.load(Ordering::Acquire) {
            return;
        }
        let run = run_of(shared.next.load(Ordering::Acquire));
        if run == seen {
            std::thread::park();
            continue;
        }
        seen = run;
        // A panic outside the task ends that run's work here, not the thread;
        // the guard has counted the job.
        shared.work_through(run);
    }
}

impl Drop for RenderPool {
    fn drop(&mut self) {
        self.shared.quit.store(true, Ordering::Release);
        for thread in &self.threads {
            thread.unpark();
        }
        for handle in self.handles.drain(..) {
            let _ = handle.join();
        }
    }
}

impl std::fmt::Debug for RenderPool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RenderPool")
            .field("workers", &self.workers())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    #[test]
    fn every_job_runs_exactly_once_run_after_run() {
        let mut pool = RenderPool::new(3, 48_000).unwrap();
        let counts: Vec<AtomicU32> = (0..64).map(|_| AtomicU32::new(0)).collect();
        for round in 0..2_000 {
            let jobs = 1 + round % 64;
            pool.run(jobs, &|index| {
                counts[index].fetch_add(1, Ordering::Relaxed);
            });
        }
        let expected = |index: usize| (0..2_000).filter(|round| index < 1 + round % 64).count();
        for (index, count) in counts.iter().enumerate() {
            assert_eq!(
                count.load(Ordering::Relaxed) as usize,
                expected(index),
                "{index}"
            );
        }
        pool.run(0, &|_| panic!("no job to run"));
    }

    #[test]
    fn a_late_worker_never_takes_a_job_of_the_next_run() {
        // Short runs one after another keep workers finishing a run while
        // the next starts, where a worker could once take a job twice.
        let mut pool = RenderPool::new(3, 48_000).unwrap();
        let counts: Vec<AtomicU32> = (0..4).map(|_| AtomicU32::new(0)).collect();
        let runs = 50_000;
        for round in 0..runs {
            let jobs = 2 + round % 3;
            pool.run(jobs, &|index| {
                counts[index].fetch_add(1, Ordering::Relaxed);
            });
        }
        let expected = |index: usize| (0..runs).filter(|round| index < 2 + round % 3).count();
        for (index, count) in counts.iter().enumerate() {
            assert_eq!(
                count.load(Ordering::Relaxed) as usize,
                expected(index),
                "{index}"
            );
        }
    }

    #[test]
    fn workers_render_against_the_caller_s_deadline() {
        let mut pool = RenderPool::new(3, 48_000).unwrap();
        let due = std::time::Instant::now() + std::time::Duration::from_millis(50);
        let seen: Vec<std::sync::Mutex<Option<std::time::Instant>>> =
            (0..64).map(|_| std::sync::Mutex::new(None)).collect();
        {
            let _scope = foniq_core::audio_deadline::until(due);
            pool.run(64, &|index| {
                std::thread::sleep(std::time::Duration::from_micros(200));
                *seen[index].lock().unwrap() = foniq_core::audio_deadline::current();
            });
        }
        assert!(seen.iter().all(|slot| *slot.lock().unwrap() == Some(due)));
        // Without one, none is passed on, and a worker keeps none after.
        pool.run(8, &|index| {
            *seen[index].lock().unwrap() = foniq_core::audio_deadline::current();
        });
        assert!(seen[..8].iter().all(|slot| slot.lock().unwrap().is_none()));
    }

    #[test]
    fn jobs_really_run_on_several_threads() {
        let mut pool = RenderPool::new(3, 48_000).unwrap();
        let threads = std::sync::Mutex::new(std::collections::HashSet::new());
        for _ in 0..200 {
            pool.run(8, &|_| {
                // Long enough that the workers wake while jobs remain.
                std::thread::sleep(std::time::Duration::from_micros(200));
                threads.lock().unwrap().insert(std::thread::current().id());
            });
        }
        assert!(threads.lock().unwrap().len() > 1);
    }

    /// Jobs write their own slot through a raw pointer, as chains do, and the
    /// caller reads every slot between runs: a double run, a late write or a
    /// write the caller cannot see would show as a wrong value.
    #[test]
    fn jobs_write_their_own_slot_and_the_caller_sees_it_after_each_run() {
        struct Slots(*mut u64);
        // SAFETY: each job writes only its own slot, as the test checks.
        unsafe impl Sync for Slots {}
        impl Slots {
            fn slot(&self, index: usize) -> *mut u64 {
                // SAFETY: the caller passes an index inside the vector.
                unsafe { self.0.add(index) }
            }
        }
        let mut pool = RenderPool::new(3, 48_000).unwrap();
        let mut slots = vec![0u64; 16];
        for round in 1..=5_000u64 {
            let jobs = 2 + (round as usize) % 15;
            let shared = Slots(slots.as_mut_ptr());
            pool.run(jobs, &|index| {
                // SAFETY: `index < jobs <= 16`, and no other job has this index.
                let slot = unsafe { &mut *shared.slot(index) };
                assert_eq!(*slot, if round == 1 { 0 } else { slot_before(round, index) });
                *slot = round;
            });
            for (index, slot) in slots.iter().enumerate() {
                let expected = if index < jobs { round } else { slot_before(round, index) };
                assert_eq!(*slot, expected, "round {round} slot {index}");
            }
        }
    }

    /// The last round before `round` that ran job `index`.
    fn slot_before(round: u64, index: usize) -> u64 {
        (1..round)
            .rev()
            .find(|&before| index < 2 + (before as usize) % 15)
            .unwrap_or(0)
    }

    #[test]
    fn a_panic_outside_the_task_still_ends_the_run_and_keeps_the_workers() {
        /// A payload whose drop panics, which happens outside the task's own guard.
        struct Bomb;
        impl Drop for Bomb {
            fn drop(&mut self) {
                if !std::thread::panicking() {
                    panic!("payload drop");
                }
            }
        }
        let mut pool = RenderPool::new(2, 48_000).unwrap();
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let ran = AtomicU32::new(0);
        pool.run(8, &|index| {
            ran.fetch_add(1, Ordering::Relaxed);
            if index % 2 == 0 {
                std::panic::panic_any(Bomb);
            }
        });
        std::panic::set_hook(previous);
        assert_eq!(ran.load(Ordering::Relaxed), 8);
        // The workers are alive and the pool goes on.
        let again = AtomicU32::new(0);
        for _ in 0..100 {
            pool.run(8, &|_| {
                again.fetch_add(1, Ordering::Relaxed);
            });
        }
        assert_eq!(again.load(Ordering::Relaxed), 800);
        assert!(pool.handles.iter().all(|handle| !handle.is_finished()));
    }

    #[test]
    fn a_job_that_panics_still_ends_the_run() {
        let mut pool = RenderPool::new(2, 48_000).unwrap();
        let ran = AtomicU32::new(0);
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        pool.run(6, &|index| {
            if index == 3
                && std::thread::current()
                    .name()
                    .is_some_and(|n| n.starts_with("foniq"))
            {
                panic!("a chain failed");
            }
            ran.fetch_add(1, Ordering::Relaxed);
        });
        std::panic::set_hook(previous);
        assert!(ran.load(Ordering::Relaxed) >= 5);
        // The pool goes on.
        pool.run(4, &|_| {
            ran.fetch_add(1, Ordering::Relaxed);
        });
    }
}
