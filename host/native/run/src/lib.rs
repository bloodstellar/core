//! Runs contracts with the hosts that Stellar runs them with, for programs that
//! are not written in Rust. Calls and answers cross the border as bytes.

mod hosts;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::slice;
use std::sync::{Mutex, PoisonError};

use hosts::Cache;
use stellar_wire::call::{Answer, Call};

/// The contracts of each room. The first room has the number 1.
struct Host(Mutex<Vec<Cache>>);

impl Host {
  /// Gives what `work` gives, or `None` if it gives up or there is no such room.
  fn with<T>(&self, room: u64, work: impl FnOnce(&mut Cache) -> T) -> Option<T> {
    let mut rooms = self.0.lock().unwrap_or_else(PoisonError::into_inner);
    let cache = rooms.get_mut(usize::try_from(room).ok()?.checked_sub(1)?)?;
    catch_unwind(AssertUnwindSafe(|| work(cache))).ok()
  }
}

/// Gives zero if something worked, for those who cannot ask a `Result`.
fn code<T, E>(done: Option<Result<T, E>>) -> i32 {
  match done {
    Some(Ok(_)) => 0,
    _ => 1,
  }
}

#[no_mangle]
pub extern "C" fn stellar_host_open() -> u64 {
  Box::into_raw(Box::new(Host(Mutex::new(Vec::new())))) as u64
}

/// # Safety
/// `host` must come from `stellar_host_open` and must not be used again.
#[no_mangle]
pub unsafe extern "C" fn stellar_host_close(host: u64) {
  drop(Box::from_raw(host as *mut Host));
}

/// Makes a room for the contracts of one ledger.
///
/// # Safety
/// `host` must be open.
#[no_mangle]
pub unsafe extern "C" fn stellar_host_room(host: u64) -> u64 {
  let host = &*(host as *const Host);
  let mut rooms = host.0.lock().unwrap_or_else(PoisonError::into_inner);
  rooms.push(Cache::Nothing);
  rooms.len() as u64
}

/// Forgets the contracts of a room and gets it ready for a version of the protocol.
///
/// # Safety
/// `host` must be open.
#[no_mangle]
pub unsafe extern "C" fn stellar_host_start(host: u64, room: u64, version: u32) -> i32 {
  let host = &*(host as *const Host);
  code(host.with(room, |cache| Cache::new(version).map(|new| *cache = new)))
}

/// Makes a contract ready to run.
///
/// # Safety
/// `host` must be open, and `wasm` must point to `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn stellar_host_learn(
  host: u64,
  room: u64,
  wasm: *const u8,
  len: usize,
) -> i32 {
  let host = &*(host as *const Host);
  let wasm = slice::from_raw_parts(wasm, len);
  code(host.with(room, |cache| cache.learn(wasm)))
}

/// Drops the contract with this hash.
///
/// # Safety
/// `host` must be open, and `name` must point to `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn stellar_host_forget(
  host: u64,
  room: u64,
  name: *const u8,
  len: usize,
) -> i32 {
  let host = &*(host as *const Host);
  let Ok(name) = slice::from_raw_parts(name, len).try_into() else {
    return 1;
  };
  code(host.with(room, |cache| cache.forget(name)))
}

/// Runs a call. Gives the answer for `stellar_host_take`, and writes down how
/// many bytes it has.
///
/// # Safety
/// `host` must be open, and `call` must point to `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn stellar_host_run(
  host: u64,
  room: u64,
  call: *const u8,
  len: usize,
  size: &mut u64,
) -> u64 {
  let host = &*(host as *const Host);
  let answer = match Call::read(slice::from_raw_parts(call, len)) {
    Err(_) => Answer::broken("the call cannot be read".into()),
    // a host that gives up must not take the ledger with it
    Ok(call) => match host.with(room, |cache| cache.run(&call)) {
      Some(Ok(answer)) => answer,
      Some(Err(why)) => Answer::broken(why),
      None => Answer::broken("the host gave up".into()),
    },
  };
  let bytes = answer.write();
  *size = bytes.len() as u64;
  Box::into_raw(Box::new(bytes)) as u64
}

/// Copies an answer to `out` and lets go of it.
///
/// # Safety
/// `answer` must come from `stellar_host_run` and must not be used again, and
/// `out` must have room for as many bytes as were announced.
#[no_mangle]
pub unsafe extern "C" fn stellar_host_take(answer: u64, out: *mut u8, len: usize) {
  let bytes = Box::from_raw(answer as *mut Vec<u8>);
  let n = bytes.len().min(len);
  slice::from_raw_parts_mut(out, n).copy_from_slice(&bytes[..n]);
}
