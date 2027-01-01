//! Internal native stack probing for pest.
//!
//! jjir fork: pure Rust on every target. Upstream read the stack pointer with
//! `psm` (assembly built by a C toolchain) and probed only six targets; here
//! the stack pointer is the address of a local, and the stack's lower bound
//! comes from the OS (`pthread` on Unix, `GetCurrentThreadStackLimits` on
//! Windows), read once per thread.

#![warn(missing_docs, rust_2018_idioms, unused_qualifications)]

use std::cell::Cell;

/// Returns the remaining native stack space in bytes, if known.
///
/// Returns `None` when the stack bounds are unavailable.
#[inline]
pub fn remaining_stack() -> Option<usize> {
    let sp = stack_pointer();
    let limit = stack_limit()?;
    Some(sp.saturating_sub(limit))
}

/// The current stack pointer, to within this frame: the address of a local.
/// Stacks grow down on every target this crate probes.
#[inline(always)]
fn stack_pointer() -> usize {
    let marker = 0u8;
    core::hint::black_box(core::ptr::addr_of!(marker)) as usize
}

thread_local! {
    /// The lowest usable stack address of this thread, once queried.
    static LIMIT: Cell<Option<Option<usize>>> = const { Cell::new(None) };
}

fn stack_limit() -> Option<usize> {
    LIMIT
        .try_with(|cached| {
            if let Some(limit) = cached.get() {
                return limit;
            }
            let limit = query_stack_limit();
            cached.set(Some(limit));
            limit
        })
        .ok()
        .flatten()
}

#[cfg(target_vendor = "apple")]
fn query_stack_limit() -> Option<usize> {
    // SAFETY: both calls only read the calling thread's own attributes.
    unsafe {
        let thread = libc::pthread_self();
        let top = libc::pthread_get_stackaddr_np(thread) as usize;
        let size = libc::pthread_get_stacksize_np(thread);
        top.checked_sub(size)
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn query_stack_limit() -> Option<usize> {
    // SAFETY: `attr` is initialised by `pthread_getattr_np` before it is read,
    // and destroyed exactly once.
    unsafe {
        let mut attr: libc::pthread_attr_t = core::mem::zeroed();
        if libc::pthread_getattr_np(libc::pthread_self(), &mut attr) != 0 {
            return None;
        }
        let mut addr = core::ptr::null_mut();
        let mut size = 0;
        let mut guard = 0;
        let got_stack = libc::pthread_attr_getstack(&attr, &mut addr, &mut size) == 0;
        let got_guard = libc::pthread_attr_getguardsize(&attr, &mut guard) == 0;
        libc::pthread_attr_destroy(&mut attr);
        if !got_stack {
            return None;
        }
        // The guard page sits at the low end; count it as used, which only
        // ever reports less space than there is.
        (addr as usize).checked_add(if got_guard { guard } else { 0 })
    }
}

#[cfg(windows)]
fn query_stack_limit() -> Option<usize> {
    let (mut low, mut high) = (0usize, 0usize);
    // SAFETY: writes the calling thread's stack limits into the two locals.
    unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadStackLimits(&mut low, &mut high) };
    (low != 0).then_some(low)
}

#[cfg(not(any(
    target_vendor = "apple",
    target_os = "linux",
    target_os = "android",
    windows
)))]
fn query_stack_limit() -> Option<usize> {
    None
}

#[cfg(test)]
mod tests {
    use super::remaining_stack;

    /// On a 1 MiB thread the probe finds almost all of it, and less of it
    /// deeper down.
    #[cfg(any(target_vendor = "apple", target_os = "linux", windows))]
    #[test]
    fn native_stack_bounds_are_available() {
        std::thread::Builder::new()
            .stack_size(1024 * 1024)
            .spawn(|| {
                let top = remaining_stack().unwrap();
                // The OS rounds the requested size up to whole pages.
                assert!(top > 64 * 1024 && top <= 1024 * 1024 + 64 * 1024, "{top}");
                fn deeper(n: u32) -> usize {
                    let pad = core::hint::black_box([0u8; 4096]);
                    if n == 0 {
                        remaining_stack().unwrap() + usize::from(pad[0])
                    } else {
                        deeper(n - 1)
                    }
                }
                let deep = deeper(16);
                assert!(deep + 16 * 4096 <= top, "{deep} vs {top}");
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// The main thread has bounds too.
    #[cfg(any(target_vendor = "apple", target_os = "linux", windows))]
    #[test]
    fn the_test_thread_has_bounds() {
        assert!(remaining_stack().is_some_and(|remaining| remaining > 64 * 1024));
    }
}
