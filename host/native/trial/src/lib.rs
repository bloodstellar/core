//! Tries calls of contracts with the official hosts, to find out what they need. This is a library
//! of its own because a host that can do that counts the work of a call in another way than the
//! network does.

mod rehearsal;

use std::panic::catch_unwind;
use std::slice;

/// Tries a call to find out what it needs. Gives the answer for `stellar_trial_take`, and
/// writes down how many bytes it has.
///
/// # Safety
/// `call` must point to `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn stellar_trial_run(call: *const u8, len: usize, size: &mut u64) -> u64 {
  let call = slice::from_raw_parts(call, len);
  let bytes = catch_unwind(|| rehearsal::rehearse(call))
    .unwrap_or_else(|_| rehearsal::broken("the host gave up"));
  *size = bytes.len() as u64;
  Box::into_raw(Box::new(bytes)) as u64
}

/// Copies an answer to `out` and lets go of it.
///
/// # Safety
/// `answer` must come from `stellar_trial_run` and must not be used again, and
/// `out` must have room for as many bytes as were announced.
#[no_mangle]
pub unsafe extern "C" fn stellar_trial_take(answer: u64, out: *mut u8, len: usize) {
  let bytes = Box::from_raw(answer as *mut Vec<u8>);
  let n = bytes.len().min(len);
  slice::from_raw_parts_mut(out, n).copy_from_slice(&bytes[..n]);
}
