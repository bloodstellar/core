use super::*;
use crate::row::{Row, Totals};

const CALL_TOPICS: &[u8; 28] =
  b"\x00\x00\x00\x03\x00\x00\x00\x0f\x00\x00\x00\x07fn_call\x00\x00\x00\x00\x0d\x00\x00\x00\x20";

pub fn skim(src: &[u8], out: &mut Vec<u8>) -> Result<Totals, Error> {
  let mut totals = Totals::default();
  let mut at = 0;
  advance(src, &mut at, 8)?;
  for _ in 0..read_count(src, &mut at, NO_LIMIT, 4)? {
    skim_ledger(src, &mut at, &mut totals, out)?;
  }
  if at != src.len() {
    return Err(Error::Trailing);
  }
  Ok(totals)
}

fn skim_ledger(
  src: &[u8],
  at: &mut usize,
  totals: &mut Totals,
  out: &mut Vec<u8>,
) -> Result<(), Error> {
  let version = read_u32(src, at)?;
  if version > 2 {
    return Err(Error::Value);
  }
  if version > 0 {
    LedgerCloseMetaExt::skip(src, at)?;
  }
  let header = LedgerHeaderHistoryEntry::read(src, at)?.header;
  if version > 0 {
    GeneralizedTransactionSet::skip(src, at)?;
  } else {
    TransactionSet::skip(src, at)?;
  }
  for _ in 0..read_count(src, at, NO_LIMIT, 64)? {
    if version > 1 {
      ExtensionPoint::skip(src, at)?;
    }
    let tx_hash = take(src, at, 32)?;
    let fee_charged = read_i64(src, at)?;
    let code = read_i32(src, &mut at.clone())?;
    totals.count(code == 0 || code == 1);
    TransactionResultResult::skip(src, at)?;
    TransactionResultExt::skip(src, at)?;
    skip_changes(src, at)?;
    if let Some(call) = skim_meta(src, at)? {
      totals.calls += 1;
      Row {
        sequence: header.ledger_seq,
        close_time: header.scp_value.close_time,
        fee_charged,
        tx_hash,
        contract: call.contract,
        function: call.function,
        args: call.args,
      }
      .write(out);
    }
    if version > 1 {
      skip_changes(src, at)?;
    }
  }
  for _ in 0..read_count(src, at, NO_LIMIT, 8)? {
    UpgradeEntryMeta::skip(src, at)?;
  }
  for _ in 0..read_count(src, at, NO_LIMIT, 4)? {
    ScpHistoryEntry::skip(src, at)?;
  }
  if version > 0 {
    advance(src, at, 8)?;
    for _ in 0..read_count(src, at, NO_LIMIT, 4)? {
      LedgerKey::skip(src, at)?;
    }
  }
  if version == 1 {
    for _ in 0..read_count(src, at, NO_LIMIT, 12)? {
      LedgerEntry::skip(src, at)?;
    }
  }
  Ok(())
}

struct Call<'a> {
  contract: &'a [u8],
  function: &'a [u8],
  args: &'a [u8],
}

fn skip_changes(src: &[u8], at: &mut usize) -> Result<(), Error> {
  for _ in 0..read_count(src, at, NO_LIMIT, 8)? {
    LedgerEntryChange::skip(src, at)?;
  }
  Ok(())
}

fn skim_meta<'a>(src: &'a [u8], at: &mut usize) -> Result<Option<Call<'a>>, Error> {
  let mut ahead = *at;
  let version = read_i32(src, &mut ahead)?;
  if version < 3 {
    TransactionMeta::skip(src, at)?;
    return Ok(None);
  }
  if version > 4 {
    return Err(Error::Value);
  }
  *at = ahead;
  ExtensionPoint::skip(src, at)?;
  skip_changes(src, at)?;
  for _ in 0..read_count(src, at, NO_LIMIT, 4)? {
    if version == 3 {
      OperationMeta::skip(src, at)?;
    } else {
      OperationMetaV2::skip(src, at)?;
    }
  }
  skip_changes(src, at)?;
  let is_soroban = read_bool(src, at)?;
  if version == 3 {
    if !is_soroban {
      return Ok(None);
    }
    SorobanTransactionMetaExt::skip(src, at)?;
    for _ in 0..read_count(src, at, NO_LIMIT, 24)? {
      ContractEvent::skip(src, at)?;
    }
    ScVal::skip(src, at)?;
  } else {
    if is_soroban {
      SorobanTransactionMetaV2::skip(src, at)?;
    }
    for _ in 0..read_count(src, at, NO_LIMIT, 28)? {
      TransactionEvent::skip(src, at)?;
    }
  }
  let mut found = None;
  for _ in 0..read_count(src, at, NO_LIMIT, 28)? {
    if is_soroban && found.is_none() {
      found = call_at(src, *at)?;
    }
    DiagnosticEvent::skip(src, at)?;
  }
  Ok(found)
}

fn call_at(src: &[u8], mut at: usize) -> Result<Option<Call<'_>>, Error> {
  let at = &mut at;
  advance(src, at, 8)?;
  if read_bool(src, at)? {
    advance(src, at, 32)?;
  }
  advance(src, at, 8)?;
  if !src[*at..].starts_with(CALL_TOPICS) {
    return Ok(None);
  }
  *at += CALL_TOPICS.len();
  let contract = take(src, at, 32)?;
  if read_i32(src, at)? != 15 {
    return Ok(None);
  }
  let function = take_bytes(src, at, 32)?;
  let from = *at;
  ScVal::skip(src, at)?;
  Ok(Some(Call {
    contract,
    function,
    args: &src[from..*at],
  }))
}
