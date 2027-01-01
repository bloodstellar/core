//! The engines that the network runs contracts with, set up as the network does it: the older one
//! belongs to the protocols 20 to 28.

use std::slice;

mod older {
  use wasmi_older as wasmi;
  include!("engine.rs");
}

mod newer {
  use wasmi_newer as wasmi;
  include!("engine.rs");
}

/// Where a program runs, in one of the two engines.
enum Place {
  Older(older::Place),
  Newer(newer::Place),
}

/// Reads a file: 0 if it is refused, 1 if it is good but cannot run here, else where it runs.
///
/// # Safety
/// `wasm` must point to `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn stellar_wasmi_open(wasm: *const u8, len: usize, is_older: u32) -> u64 {
  let wasm = slice::from_raw_parts(wasm, len);
  let place = if is_older != 0 {
    older::open(wasm).map(|place| place.map(Place::Older))
  } else {
    newer::open(wasm).map(|place| place.map(Place::Newer))
  };
  match place {
    None => 0,
    Some(None) => 1,
    Some(Some(place)) => Box::into_raw(Box::new(place)) as u64,
  }
}

/// Runs an exported function: 0 if it came to its end, else why not. `fuel` is what it may use,
/// and then what is left.
///
/// # Safety
/// `place` must be open, and the pointers must be good for the lengths next to them.
#[no_mangle]
pub unsafe extern "C" fn stellar_wasmi_call(
  place: u64,
  name: *const u8,
  name_len: usize,
  args: *const u64,
  args_len: usize,
  fuel: *mut u64,
  result: *mut u64,
) -> u32 {
  let name = std::str::from_utf8_unchecked(slice::from_raw_parts(name, name_len));
  let args = slice::from_raw_parts(args, args_len);
  match &mut *(place as *mut Place) {
    Place::Older(place) => place.call(name, args, &mut *fuel, &mut *result),
    Place::Newer(place) => place.call(name, args, &mut *fuel, &mut *result),
  }
}

/// Copies the exported memory if there is room for it, and tells its size.
///
/// # Safety
/// `place` must be open, and `out` must point to `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn stellar_wasmi_memory(place: u64, out: *mut u8, len: usize) -> u64 {
  let memory = match &*(place as *const Place) {
    Place::Older(place) => place.memory(),
    Place::Newer(place) => place.memory(),
  };
  let Some(bytes) = memory else { return 0 };
  if bytes.len() <= len {
    slice::from_raw_parts_mut(out, bytes.len()).copy_from_slice(bytes);
  }
  bytes.len() as u64
}

/// # Safety
/// `place` must be open and must not be used again.
#[no_mangle]
pub unsafe extern "C" fn stellar_wasmi_close(place: u64) {
  drop(Box::from_raw(place as *mut Place));
}
