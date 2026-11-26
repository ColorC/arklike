//! Batched heap allocator for large rule-pack WebAssembly builds.
//! Grows WASM linear memory in 16 MiB increments instead of 64 KiB steps.

use std::alloc::{GlobalAlloc, Layout};
use std::ptr::addr_of_mut;

#[cfg(target_feature = "atomics")]
compile_error!("BatchedDlmalloc requires single-threaded wasm32");

struct BatchedDlmalloc;

static mut HEAP: dlmalloc::Dlmalloc = {
    let mut heap = dlmalloc::Dlmalloc::new();
    assert!(heap.set_granularity(16 * 1024 * 1024));
    heap
};

// SAFETY: single-threaded wasm32 (enforced above); dlmalloc never reenters JS.
unsafe impl GlobalAlloc for BatchedDlmalloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        unsafe { (*addr_of_mut!(HEAP)).malloc(layout.size(), layout.align()) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        unsafe { (*addr_of_mut!(HEAP)).calloc(layout.size(), layout.align()) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { (*addr_of_mut!(HEAP)).free(ptr, layout.size(), layout.align()) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        unsafe { (*addr_of_mut!(HEAP)).realloc(ptr, layout.size(), layout.align(), size) }
    }
}

#[global_allocator]
static ALLOCATOR: BatchedDlmalloc = BatchedDlmalloc;
