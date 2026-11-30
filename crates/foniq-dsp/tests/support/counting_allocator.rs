//! A global allocator that counts the heap calls the current thread makes
//! while it is asked to, for the tests of what the audio thread runs.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    static COUNTING: Cell<bool> = const { Cell::new(false) };
    static CALLS: Cell<usize> = const { Cell::new(0) };
}

struct Counter;

#[global_allocator]
static ALLOCATOR: Counter = Counter;

fn count() {
    let _ = COUNTING.try_with(|counting| {
        if counting.get() {
            CALLS.with(|calls| calls.set(calls.get() + 1));
        }
    });
}

// SAFETY: every call goes to the system allocator unchanged; counting
// touches only thread-local cells, which allocate nothing.
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        System.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count();
        System.alloc_zeroed(layout)
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count();
        System.realloc(pointer, layout, size)
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        count();
        System.dealloc(pointer, layout)
    }
}

/// How many times `action` allocates, grows or frees on this thread.
pub fn heap_calls(action: impl FnOnce()) -> usize {
    CALLS.with(|calls| calls.set(0));
    COUNTING.with(|counting| counting.set(true));
    action();
    COUNTING.with(|counting| counting.set(false));
    CALLS.with(Cell::get)
}
