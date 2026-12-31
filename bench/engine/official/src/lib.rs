//! The engine that the network runs contracts with, set up as the network does it.

use std::slice;
use wasmi::core::{Trap, TrapCode, ValueType};
use wasmi::errors::{MemoryError, TableError};
use wasmi::{
  AsContextMut, Caller, Config, Engine, Extern, ExternType, Func, FuelConsumptionMode, FuelCosts, Instance,
  Linker, Module, ResourceLimiter, Store, Value,
};

struct Place {
  store: Store<Limits>,
  instance: Instance,
}

struct Limits;

const PAGE: usize = 65_536;

// The Blood side of the comparison has the same made up limits and functions.
impl ResourceLimiter for Limits {
  fn memory_growing(
    &mut self,
    current: usize,
    desired: usize,
    maximum: Option<usize>,
  ) -> Result<bool, MemoryError> {
    if current > 0 && desired / PAGE == 13 {
      return Err(MemoryError::OutOfBoundsGrowth);
    }
    Ok(desired <= 64 * PAGE && maximum.map_or(true, |most| desired <= most))
  }

  fn table_growing(
    &mut self,
    current: u32,
    desired: u32,
    maximum: Option<u32>,
  ) -> Result<bool, TableError> {
    if desired == 13 {
      return Err(TableError::GrowOutOfBounds {
        maximum: maximum.unwrap_or(u32::MAX),
        current,
        delta: desired - current,
      });
    }
    Ok(true)
  }
}

fn config() -> Config {
  let mut costs = FuelCosts::default();
  costs.base = 1;
  costs.entity = 3;
  costs.load = 2;
  costs.store = 1;
  costs.call = 67;
  let mut config = Config::default();
  config
    .consume_fuel(true)
    .wasm_bulk_memory(true)
    .wasm_mutable_global(true)
    .wasm_sign_extension(true)
    .wasm_saturating_float_to_int(false)
    .wasm_multi_value(false)
    .wasm_reference_types(false)
    .wasm_tail_call(false)
    .wasm_extended_const(false)
    .floats(false)
    .fuel_consumption_mode(FuelConsumptionMode::Eager)
    .set_fuel_costs(costs);
  config
}

/// What every imported function does: mixes its arguments, changes a byte of memory, uses some
/// fuel, and now and then fails.
fn mix(
  mut caller: Caller<'_, Limits>,
  index: u64,
  args: &[Value],
  results: &mut [Value],
) -> Result<(), Trap> {
  let mut x = index;
  for arg in args {
    x = x.wrapping_add(bits(arg)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 29;
  }
  if x % 61 == 7 {
    return Err(Trap::new("no"));
  }
  if caller.consume_fuel(x % 5).is_err() {
    return Err(Trap::from(TrapCode::OutOfFuel));
  }
  if let Some(memory) = caller.get_export("memory").and_then(Extern::into_memory) {
    let bytes = memory.data_mut(caller.as_context_mut());
    if !bytes.is_empty() {
      let at = (x % bytes.len() as u64) as usize;
      bytes[at] = bytes[at].wrapping_add(1);
    }
  }
  if let Some(result) = results.first_mut() {
    *result = value(result.ty(), x);
  }
  Ok(())
}

fn bits(value: &Value) -> u64 {
  match value {
    Value::I32(x) => u64::from(*x as u32),
    Value::I64(x) => *x as u64,
    _ => 0,
  }
}

fn value(kind: ValueType, bits: u64) -> Value {
  match kind {
    ValueType::I32 => Value::I32(bits as i32),
    _ => Value::I64(bits as i64),
  }
}

fn start(engine: &Engine, module: &Module) -> Option<Place> {
  let mut store = Store::new(engine, Limits);
  store.limiter(|limits| limits);
  let mut linker = Linker::new(engine);
  for (index, import) in module.imports().enumerate() {
    let ExternType::Func(kind) = import.ty().clone() else { return None };
    let run = move |caller: Caller<'_, Limits>, args: &[Value], results: &mut [Value]| {
      mix(caller, index as u64, args, results)
    };
    let func = Func::new(store.as_context_mut(), kind, run);
    // one function under a name is enough for this comparison
    linker.define(import.module(), import.name(), func).ok()?;
  }
  let instance = linker.instantiate(store.as_context_mut(), module).ok()?;
  let instance = instance.ensure_no_start(store.as_context_mut()).ok()?;
  Some(Place { store, instance })
}

/// Reads a file: 0 if it is refused, 1 if it is good but cannot run here, else where it runs.
///
/// # Safety
/// `wasm` must point to `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn stellar_wasmi_open(wasm: *const u8, len: usize) -> u64 {
  let engine = Engine::new(&config());
  let Ok(module) = Module::new(&engine, slice::from_raw_parts(wasm, len)) else { return 0 };
  start(&engine, &module).map_or(1, |place| Box::into_raw(Box::new(place)) as u64)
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
  let place = &mut *(place as *mut Place);
  let name = std::str::from_utf8_unchecked(slice::from_raw_parts(name, name_len));
  let args = slice::from_raw_parts(args, args_len);
  let Some(func) = place.instance.get_func(&place.store, name) else { return 99 };
  let kind = func.ty(&place.store);
  let args: Vec<Value> =
    kind.params().iter().zip(args).map(|(kind, bits)| value(*kind, *bits)).collect();
  let mut results: Vec<Value> = kind.results().iter().map(|kind| value(*kind, 0)).collect();
  let _ = place.store.reset_fuel();
  let _ = place.store.add_fuel(*fuel);
  let end = func.call(&mut place.store, &args, &mut results);
  *fuel -= place.store.fuel_consumed().unwrap_or(0);
  *result = results.first().map_or(0, bits);
  let Err(wasmi::Error::Trap(trap)) = end else { return if end.is_ok() { 0 } else { 98 } };
  match trap.trap_code() {
    Some(TrapCode::UnreachableCodeReached) => 1,
    Some(TrapCode::MemoryOutOfBounds) => 2,
    Some(TrapCode::TableOutOfBounds) => 3,
    Some(TrapCode::IndirectCallToNull) => 4,
    Some(TrapCode::BadSignature) => 5,
    Some(TrapCode::IntegerDivisionByZero) => 6,
    Some(TrapCode::IntegerOverflow) => 7,
    Some(TrapCode::StackOverflow) => 8,
    Some(TrapCode::OutOfFuel) => 9,
    Some(TrapCode::GrowthOperationLimited) => 10,
    Some(TrapCode::BadConversionToInteger) => 97,
    None => 11,
  }
}

/// Copies the exported memory if there is room for it, and tells its size.
///
/// # Safety
/// `place` must be open, and `out` must point to `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn stellar_wasmi_memory(place: u64, out: *mut u8, len: usize) -> u64 {
  let place = &mut *(place as *mut Place);
  let Some(memory) = place.instance.get_memory(&place.store, "memory") else { return 0 };
  let bytes = memory.data(&place.store);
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
