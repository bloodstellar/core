//! The official hosts, one for every version of the protocol. All of them do
//! the same with a call, but each has types of its own, so what they share is
//! written once and expanded for each.

use stellar_wire::call::{Answer, Call, End};

// deep enough for whatever the ledger holds
const MOST_DEPTH: u32 = 1000;
const MOST_BYTES: usize = 5 * 1024 * 1024;

/// Runs a call and turns what comes back into an answer. `$invoke` is where the
/// versions differ.
macro_rules! host {
  ($host:ident, $rent:expr, $invoke:expr) => {
    use super::*;
    use $host::budget::Budget;
    use $host::e2e_invoke::{extract_rent_changes, InvokeHostFunctionResult, LedgerEntryChange};
    use $host::fees::{compute_rent_fee, RentFeeConfiguration};
    use $host::xdr::{
      LedgerEntry, LedgerEntryData, LedgerEntryExt, Limited, Limits, ReadXdr, ScErrorCode,
      ScErrorType, TtlEntry, WriteXdr,
    };
    use $host::{HostError, LedgerInfo};

    fn decode<T: ReadXdr>(bytes: &[u8]) -> Result<T, HostError> {
      let limits = Limits {
        depth: MOST_DEPTH,
        len: bytes.len(),
      };
      T::read_xdr(&mut Limited::new(bytes, limits)).map_err(|_| broken())
    }

    fn encode<T: WriteXdr>(value: &T) -> Result<Vec<u8>, HostError> {
      let mut out = Vec::new();
      let limits = Limits {
        depth: MOST_DEPTH,
        len: MOST_BYTES,
      };
      value
        .write_xdr(&mut Limited::new(&mut out, limits))
        .map_err(|_| broken())?;
      Ok(out)
    }

    fn broken() -> HostError {
      (ScErrorType::Value, ScErrorCode::InternalError).into()
    }

    /// New and changed entries, each with the lifetime that came with it.
    fn effects(changes: Vec<LedgerEntryChange>) -> Result<Vec<Vec<u8>>, HostError> {
      let mut entries = Vec::new();
      for change in changes {
        if let (false, Some(entry)) = (change.read_only, change.encoded_new_value) {
          entries.push(entry);
        }
        let Some(life) = change.ttl_change else {
          continue;
        };
        if life.new_live_until_ledger <= life.old_live_until_ledger {
          continue;
        }
        let name: [u8; 32] = life.key_hash.try_into().map_err(|_| broken())?;
        entries.push(encode(&LedgerEntry {
          last_modified_ledger_seq: 0,
          data: LedgerEntryData::Ttl(TtlEntry {
            key_hash: name.into(),
            live_until_ledger_seq: life.new_live_until_ledger,
          }),
          ext: LedgerEntryExt::V0,
        })?);
      }
      Ok(entries)
    }

    fn good(call: &Call, result: InvokeHostFunctionResult) -> Result<End, HostError> {
      let rent: RentFeeConfiguration = ($rent)(&call.rent);
      let value = result.encoded_invoke_result?;
      let rent_fee = compute_rent_fee(
        &extract_rent_changes(&result.ledger_changes),
        &rent,
        call.sequence,
      );
      let entries = effects(result.ledger_changes)?;
      Ok(End::Good {
        value,
        entries,
        events: result.encoded_contract_events,
        rent_fee,
      })
    }

    fn is_broken(call: &Call, why: &HostError) -> bool {
      // a contract could make version 20 and 21 believe that the host failed
      why.error.is_code(ScErrorCode::InternalError)
        && (call.version < 22 || !why.error.is_type(ScErrorType::Contract))
    }

    pub fn run(cache: &Cache, call: &Call) -> Result<Answer, String> {
      let budget = Budget::try_from_configs(
        call.instructions.into(),
        call.memory.into(),
        decode(call.work_prices).map_err(|why| why.to_string())?,
        decode(call.memory_prices).map_err(|why| why.to_string())?,
      )
      .map_err(|why| why.to_string())?;
      let ledger = LedgerInfo {
        protocol_version: call.version,
        sequence_number: call.sequence,
        timestamp: call.time,
        network_id: call.network,
        base_reserve: call.base_reserve,
        min_temp_entry_ttl: call.min_temporary_ttl,
        min_persistent_entry_ttl: call.min_persistent_ttl,
        max_entry_ttl: call.max_ttl,
      };
      let result = ($invoke)(&budget, cache, call, ledger).and_then(|result| good(call, result));
      let (end, note) = match result {
        Ok(end) => (end, String::new()),
        Err(why) => (
          if is_broken(call, &why) {
            End::Broken
          } else {
            End::Failed
          },
          format!("{:?}", why.error),
        ),
      };
      Ok(Answer {
        end,
        instructions: budget
          .get_cpu_insns_consumed()
          .map_err(|why| why.to_string())?,
        memory: budget
          .get_mem_bytes_consumed()
          .map_err(|why| why.to_string())?,
        note,
      })
    }
  };
}

/// Since version 23 the contracts of the ledger are kept ready to run.
macro_rules! workshop {
  ($host:ident, $newest:expr) => {
    use $host::budget::AsBudget;
    use $host::xdr::{ContractCostParams, Hash};
    use $host::{CompilationContext, Error, ErrorHandler, ModuleCache, Val};

    /// Where contracts are made ready. Nobody pays for that, so nothing is
    /// counted.
    #[derive(Clone)]
    struct Workshop(Budget);

    impl Workshop {
      fn new() -> Result<Self, HostError> {
        let free = || ContractCostParams(Default::default());
        Ok(Self(Budget::try_from_configs(
          u64::MAX,
          u64::MAX,
          free(),
          free(),
        )?))
      }
    }

    impl AsBudget for Workshop {
      fn as_budget(&self) -> &Budget {
        &self.0
      }
    }

    impl ErrorHandler for Workshop {
      fn map_err<T, E>(&self, result: Result<T, E>) -> Result<T, HostError>
      where
        Error: From<E>,
        E: std::fmt::Debug,
      {
        result.map_err(HostError::from)
      }

      fn error(&self, error: Error, _msg: &str, _args: &[Val]) -> HostError {
        error.into()
      }
    }

    impl CompilationContext for Workshop {}

    pub fn open() -> Result<ModuleCache, String> {
      Workshop::new()
        .and_then(|shop| ModuleCache::new(&shop))
        .map_err(|why| why.to_string())
    }

    pub fn learn(cache: &ModuleCache, code: &[u8]) -> Result<(), String> {
      Workshop::new()
        .and_then(|shop| cache.parse_and_cache_module_simple(&shop, $newest, code))
        .map_err(|why| why.to_string())
    }

    pub fn forget(cache: &ModuleCache, name: [u8; 32]) -> Result<(), String> {
      cache
        .remove_module(&Hash(name))
        .map(|_| ())
        .map_err(|why| why.to_string())
    }
  };
}

macro_rules! rent {
  ($rent:expr) => {
    RentFeeConfiguration {
      fee_per_rent_1kb: $rent.per_kb,
      fee_per_write_1kb: $rent.write_per_kb,
      fee_per_write_entry: $rent.per_write,
      persistent_rent_rate_denominator: $rent.persistent_rate,
      temporary_rent_rate_denominator: $rent.temporary_rate,
    }
  };
}

/// Entries that are there, and their lifetimes on their own.
fn apart<'a>(call: &Call<'a>) -> (Vec<&'a [u8]>, Vec<Vec<u8>>) {
  let there = || call.held.iter().filter(|held| !held.entry.is_empty());
  let lives = there().map(|held| match held.live_until {
    0 => Vec::new(),
    until => [&held.name[..], &until.to_be_bytes()].concat(),
  });
  (there().map(|held| held.entry).collect(), lives.collect())
}

macro_rules! early {
  ($name:ident, $host:ident) => {
    pub mod $name {
      host!(
        $host,
        |rent: &stellar_wire::call::Rent| RentFeeConfiguration {
          fee_per_write_1kb: rent.per_kb,
          fee_per_write_entry: rent.per_write,
          persistent_rent_rate_denominator: rent.persistent_rate,
          temporary_rent_rate_denominator: rent.temporary_rate,
        },
        |budget: &Budget, _: &Cache, call: &Call, ledger| {
          let (entries, lives) = apart(call);
          let lives: Vec<&[u8]> = lives.iter().map(Vec::as_slice).collect();
          $host::e2e_invoke::invoke_host_function(
            budget,
            false,
            call.function,
            call.resources,
            call.source,
            call.auth.clone().into_iter(),
            ledger,
            entries.into_iter(),
            lives.into_iter(),
            &call.seed[..],
            &mut Vec::new(),
          )
        }
      );
    }
  };
}

macro_rules! middle {
  ($name:ident, $kind:ident, $host:ident, $newest:expr) => {
    pub mod $name {
      host!(
        $host,
        |rent: &stellar_wire::call::Rent| rent!(rent),
        |budget: &Budget, cache: &Cache, call: &Call, ledger| {
          let Cache::$kind(cache) = cache else {
            return Err(broken());
          };
          let (entries, lives) = apart(call);
          let lives: Vec<&[u8]> = lives.iter().map(Vec::as_slice).collect();
          $host::e2e_invoke::invoke_host_function(
            budget,
            false,
            call.function,
            call.resources,
            &call.restored,
            call.source,
            call.auth.clone().into_iter(),
            ledger,
            entries.into_iter(),
            lives.into_iter(),
            &call.seed[..],
            &mut Vec::new(),
            None,
            Some(cache.clone()),
          )
        }
      );
      workshop!($host, $newest);
    }
  };
}

macro_rules! late {
  ($name:ident, $kind:ident, $host:ident, $newest:expr) => {
    pub mod $name {
      host!(
        $host,
        |rent: &stellar_wire::call::Rent| rent!(rent),
        |budget: &Budget, cache: &Cache, call: &Call, ledger| {
          let Cache::$kind(cache) = cache else {
            return Err(broken());
          };
          let held = call.held.iter().map(|held| {
            let entry = (!held.entry.is_empty()).then_some(held.entry);
            let life = (held.live_until != 0).then_some($host::e2e_invoke::TtlLedgerEntryMeta {
              live_until_ledger: held.live_until,
              entry_size_for_rent: held.size_for_rent,
            });
            (entry, life)
          });
          $host::e2e_invoke::invoke_host_function(
            budget,
            false,
            call.function,
            call.resources,
            &call.restored,
            call.source,
            call.auth.clone().into_iter(),
            ledger,
            held,
            &call.seed[..],
            &mut Vec::new(),
            None,
            Some(cache.clone()),
          )
        }
      );
      workshop!($host, $newest);
    }
  };
}

early!(v21, host21);
early!(v22, host22);
middle!(v23, V23, host23, 23);
middle!(v24, V24, host24, 24);
middle!(v25, V25, host25, 25);
middle!(v26, V26, host26, 26);
middle!(v27, V27, host27, 27);
late!(v28, V28, host28, 28);
late!(v29, V29, host29, 29);
late!(v30, V30, host30, 30);

macro_rules! cache {
  ($($version:literal => $name:ident, $kind:ident, $host:ident;)*) => {
    /// The contracts that are ready to run, for a version that keeps them.
    pub enum Cache {
      Nothing,
      $($kind($host::ModuleCache),)*
    }

    impl Cache {
      pub fn new(version: u32) -> Result<Self, String> {
        match version {
          $($version => $name::open().map(Self::$kind),)*
          _ => Ok(Self::Nothing),
        }
      }

      pub fn learn(&self, code: &[u8]) -> Result<(), String> {
        match self {
          Self::Nothing => Ok(()),
          $(Self::$kind(cache) => $name::learn(cache, code),)*
        }
      }

      pub fn forget(&self, name: [u8; 32]) -> Result<(), String> {
        match self {
          Self::Nothing => Ok(()),
          $(Self::$kind(cache) => $name::forget(cache, name),)*
        }
      }

      pub fn run(&self, call: &Call) -> Result<Answer, String> {
        match call.version {
          20 | 21 => v21::run(self, call),
          22 => v22::run(self, call),
          $($version => $name::run(self, call),)*
          other => Err(format!("there is no host for version {other}")),
        }
      }
    }
  };
}

cache! {
  23 => v23, V23, host23;
  24 => v24, V24, host24;
  25 => v25, V25, host25;
  26 => v26, V26, host26;
  27 => v27, V27, host27;
  28 => v28, V28, host28;
  29 => v29, V29, host29;
  30 => v30, V30, host30;
}
