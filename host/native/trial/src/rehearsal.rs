//! Tries a call that does not know yet what it needs: which entries of the ledger, how
//! much work, and whose permission.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use stellar_wire::bytes::{put_bytes, put_i64, put_list, put_u32, Reader};
use stellar_wire::call::Call;

const GOOD: u32 = 0;
const FAILED: u32 = 1;
const BROKEN: u32 = 2;
const MISSING: u32 = 3;

const MOST_DEPTH: u32 = 1000;

pub fn broken(why: &str) -> Vec<u8> {
  let mut out = Vec::new();
  put_u32(&mut out, BROKEN);
  put_bytes(&mut out, why.as_bytes());
  put_list(&mut out, &[]);
  out
}

/// The bytes of the call are followed by the key of each entry in it, and by how its
/// permissions are meant: 0 to find out whose are needed, as long as the contract that is
/// called asks for them itself, 1 to find out all, 2 to check those in the call.
pub fn rehearse(bytes: &[u8]) -> Vec<u8> {
  let mut r = Reader::new(bytes);
  let read = Call::read_from(&mut r).and_then(|call| {
    let keys = r.list(|r| r.bytes())?;
    let mode = r.u32()?;
    r.end()?;
    Ok((call, keys, mode))
  });
  match read {
    Ok((call, keys, mode)) => run(&call, &keys, mode).unwrap_or_else(|why| broken(&why)),
    Err(_) => broken("the call cannot be read"),
  }
}

/// `$recording` says how a version is told to find out whose permission is needed, and
/// whether only the contract that is called may ask for it.
macro_rules! rehearsal {
  ($name:ident, $host:ident, $version:literal, $recording:expr) => {
    mod $name {
      use super::*;
      use $host::budget::Budget;
      use $host::e2e_invoke::{
        extract_rent_changes, invoke_host_function_in_recording_mode, RecordingInvocationAuthMode,
      };
      use $host::fees::{compute_rent_fee, RentFeeConfiguration};
      use $host::storage::{EntryWithLiveUntil, SnapshotSource};
      use $host::xdr::{
        LedgerKey, Limited, Limits, ReadXdr, ScError, ScErrorCode, ScErrorType, WriteXdr,
      };
      use $host::{HostError, LedgerInfo};

      fn limits(len: usize) -> Limits {
        Limits {
          depth: MOST_DEPTH,
          len,
        }
      }

      fn decode<T: ReadXdr>(bytes: &[u8]) -> Result<T, String> {
        T::read_xdr(&mut Limited::new(bytes, limits(bytes.len()))).map_err(|why| why.to_string())
      }

      fn encode<T: WriteXdr>(value: &T) -> Result<Vec<u8>, String> {
        value
          .to_xdr(limits(usize::MAX))
          .map_err(|why| why.to_string())
      }

      fn encode_all<T: WriteXdr>(values: &[T]) -> Result<Vec<Vec<u8>>, String> {
        values.iter().map(encode).collect()
      }

      /// The entries that whoever asks has sent along. When the call wants another one, it
      /// ends there, and starts again when that one has been sent too.
      struct Known {
        entries: HashMap<Vec<u8>, Option<EntryWithLiveUntil>>,
        missing: RefCell<Option<Vec<u8>>>,
      }

      impl SnapshotSource for Known {
        fn get(&self, key: &Rc<LedgerKey>) -> Result<Option<EntryWithLiveUntil>, HostError> {
          let stop = || HostError::from((ScErrorType::Storage, ScErrorCode::InternalError));
          let name = encode(key.as_ref()).map_err(|_| stop())?;
          if let Some(entry) = self.entries.get(&name) {
            return Ok(entry.clone());
          }
          self.missing.borrow_mut().get_or_insert(name);
          Err(stop())
        }
      }

      pub fn run(call: &Call, keys: &[&[u8]], mode: u32) -> Result<Vec<u8>, String> {
        let entries = keys.iter().zip(&call.held).map(|(key, held)| {
          let entry = if held.entry.is_empty() {
            None
          } else {
            let life = (held.live_until != 0).then_some(held.live_until);
            Some((Rc::new(decode(held.entry)?), life))
          };
          Ok((key.to_vec(), entry))
        });
        let known = Rc::new(Known {
          entries: entries.collect::<Result<_, String>>()?,
          missing: RefCell::new(None),
        });
        let budget = Budget::try_from_configs(
          call.instructions.into(),
          call.memory.into(),
          decode(call.work_prices)?,
          decode(call.memory_prices)?,
        )
        .map_err(|why| why.to_string())?;
        let ledger = LedgerInfo {
          protocol_version: $version,
          sequence_number: call.sequence,
          timestamp: call.time,
          network_id: call.network,
          base_reserve: call.base_reserve,
          min_temp_entry_ttl: call.min_temporary_ttl,
          min_persistent_entry_ttl: call.min_persistent_ttl,
          max_entry_ttl: call.max_ttl,
        };
        let auth = if mode == 2 {
          let given: Result<_, String> = call.auth.iter().map(|entry| decode(entry)).collect();
          RecordingInvocationAuthMode::Enforcing(given?)
        } else {
          RecordingInvocationAuthMode::Recording(($recording)(mode == 0))
        };
        let mut seen = Vec::new();
        let result = invoke_host_function_in_recording_mode(
          &budget,
          true,
          &decode(call.function)?,
          &decode(call.source)?,
          auth,
          ledger,
          known.clone(),
          call.seed,
          &mut seen,
        );
        let mut out = Vec::new();
        if let Some(key) = known.missing.take() {
          put_u32(&mut out, MISSING);
          put_bytes(&mut out, &key);
          return Ok(out);
        }
        let failed = |why: HostError| -> Result<Vec<u8>, String> {
          let mut out = Vec::new();
          put_u32(&mut out, FAILED);
          let error = ScError::try_from(why.error).map_err(|why| format!("{why:?}"))?;
          put_bytes(&mut out, &encode(&error)?);
          put_list(&mut out, &encode_all(&seen)?);
          Ok(out)
        };
        let result = match result {
          Ok(result) => result,
          Err(why) => return failed(why),
        };
        let value = match result.invoke_result {
          Ok(value) => value,
          Err(why) => return failed(why),
        };
        let rent = RentFeeConfiguration {
          fee_per_rent_1kb: call.rent.per_kb,
          fee_per_write_1kb: call.rent.write_per_kb,
          fee_per_write_entry: call.rent.per_write,
          persistent_rent_rate_denominator: call.rent.persistent_rate,
          temporary_rent_rate_denominator: call.rent.temporary_rate,
        };
        put_u32(&mut out, GOOD);
        put_bytes(&mut out, &encode(&value)?);
        put_bytes(&mut out, &encode(&result.resources)?);
        put_u32(&mut out, result.restored_rw_entry_indices.len() as u32);
        for index in &result.restored_rw_entry_indices {
          put_u32(&mut out, *index);
        }
        put_list(&mut out, &encode_all(&result.auth)?);
        put_list(&mut out, &encode_all(&result.contract_events)?);
        let changes = extract_rent_changes(&result.ledger_changes);
        put_i64(&mut out, compute_rent_fee(&changes, &rent, call.sequence));
        put_list(&mut out, &encode_all(&seen)?);
        let changes = result.ledger_changes.iter();
        let written: Vec<_> = changes.filter(|change| !change.read_only).collect();
        put_u32(&mut out, written.len() as u32);
        for change in written {
          put_bytes(&mut out, &change.encoded_key);
          put_bytes(
            &mut out,
            change.encoded_new_value.as_deref().unwrap_or_default(),
          );
        }
        Ok(out)
      }
    }
  };
}

rehearsal!(v23, host23, 23, |only_first| only_first);
rehearsal!(v24, host24, 24, |only_first| only_first);
rehearsal!(v25, host25, 25, |only_first| only_first);
rehearsal!(v26, host26, 26, |only_first| only_first);
rehearsal!(v27, host27, 27, |only_first| {
  host27::e2e_invoke::RecordingInvocationAuthParams::new(only_first, false)
});
rehearsal!(v28, host28, 28, |only_first| {
  host28::e2e_invoke::RecordingInvocationAuthParams::new(only_first, false)
});
rehearsal!(v29, host29, 29, |only_first| {
  host29::e2e_invoke::RecordingInvocationAuthParams::new(only_first, false)
});
rehearsal!(v30, host30, 30, |only_first| {
  host30::e2e_invoke::RecordingInvocationAuthParams::new(only_first, false)
});

fn run(call: &Call, keys: &[&[u8]], mode: u32) -> Result<Vec<u8>, String> {
  match call.version {
    23 => v23::run(call, keys, mode),
    24 => v24::run(call, keys, mode),
    25 => v25::run(call, keys, mode),
    26 => v26::run(call, keys, mode),
    27 => v27::run(call, keys, mode),
    28 => v28::run(call, keys, mode),
    29 => v29::run(call, keys, mode),
    // the hosts of versions 20 to 22 cannot find out about every permission, so for them
    // the answer is a good guess by the rules of the newest one
    _ => v30::run(call, keys, mode),
  }
}
