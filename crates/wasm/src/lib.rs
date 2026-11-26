//! WebAssembly build of `td_core`.
//!
//! Exports four C-ABI functions requiring no generated JS glue:
//! - `gt_alloc(len) -> ptr`
//! - `gt_free(ptr, len)`
//! - `gt_call(ptr, len) -> ptr`
//! - `gt_result_len() -> len`

#![deny(unsafe_op_in_unsafe_fn)]

#[cfg(feature = "ak-rules")]
mod ak_bridge;
#[cfg(all(target_arch = "wasm32", feature = "ak-rules"))]
mod allocator;
pub mod api;

use std::cell::RefCell;

thread_local! {
    static ENGINE: RefCell<api::Engine> = RefCell::new(api::Engine::new());
    static RESULT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[no_mangle]
pub extern "C" fn gt_alloc(len: usize) -> *mut u8 {
    let mut v: Vec<u8> = Vec::with_capacity(len.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// # Safety
/// `ptr` must come from `gt_alloc(len)` with the same `len`, and not be used afterwards.
#[no_mangle]
pub unsafe extern "C" fn gt_free(ptr: *mut u8, len: usize) {
    drop(unsafe { Vec::from_raw_parts(ptr, 0, len.max(1)) });
}

/// # Safety
/// `ptr` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn gt_call(ptr: *const u8, len: usize) -> *const u8 {
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    let response = match std::str::from_utf8(bytes) {
        Ok(text) => ENGINE.with(|e| e.borrow_mut().handle(text)),
        Err(_) => r#"{"ok":false,"error":"request is not valid UTF-8"}"#.to_string(),
    };
    RESULT.with(|r| {
        let mut r = r.borrow_mut();
        *r = response.into_bytes();
        r.as_ptr()
    })
}

#[no_mangle]
pub extern "C" fn gt_result_len() -> usize {
    RESULT.with(|r| r.borrow().len())
}
