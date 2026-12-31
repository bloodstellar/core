//! The official stellar-xdr crate, used the usual way: decode all of a ledger, then read it.

use stellar_xdr::{
  ContractEventBody, DiagnosticEvent, Error, LedgerCloseMeta, LedgerCloseMetaBatch, LedgerHeader,
  Limited, Limits, ReadXdr, ScVal, TransactionMeta, TransactionResultPair, TransactionResultResult,
  WriteXdr,
};

use crate::row::{Row, Totals};

fn limits(len: usize) -> Limits {
  Limits { depth: 1500, len }
}

pub fn decode(raw: &[u8]) -> Result<LedgerCloseMetaBatch, Error> {
  LedgerCloseMetaBatch::read_xdr_to_end(&mut Limited::new(raw, limits(raw.len())))
}

pub fn encode(batch: &LedgerCloseMetaBatch, out: &mut Vec<u8>) -> Result<(), Error> {
  batch.write_xdr(&mut Limited::new(out, limits(usize::MAX)))
}

pub fn extract(
  batch: &LedgerCloseMetaBatch,
  scratch: &mut Vec<u8>,
  out: &mut Vec<u8>,
) -> Result<Totals, Error> {
  let mut totals = Totals::default();
  for meta in batch.ledger_close_metas.iter() {
    match meta {
      LedgerCloseMeta::V0(ledger) => {
        for tx in ledger.tx_processing.iter() {
          extract_transaction(
            &ledger.ledger_header.header,
            &tx.result,
            &tx.tx_apply_processing,
            &mut totals,
            scratch,
            out,
          )?;
        }
      }
      LedgerCloseMeta::V1(ledger) => {
        for tx in ledger.tx_processing.iter() {
          extract_transaction(
            &ledger.ledger_header.header,
            &tx.result,
            &tx.tx_apply_processing,
            &mut totals,
            scratch,
            out,
          )?;
        }
      }
      LedgerCloseMeta::V2(ledger) => {
        for tx in ledger.tx_processing.iter() {
          extract_transaction(
            &ledger.ledger_header.header,
            &tx.result,
            &tx.tx_apply_processing,
            &mut totals,
            scratch,
            out,
          )?;
        }
      }
    }
  }
  Ok(totals)
}

fn extract_transaction(
  header: &LedgerHeader,
  pair: &TransactionResultPair,
  meta: &TransactionMeta,
  totals: &mut Totals,
  scratch: &mut Vec<u8>,
  out: &mut Vec<u8>,
) -> Result<(), Error> {
  totals.count(matches!(
    pair.result.result,
    TransactionResultResult::TxSuccess(_) | TransactionResultResult::TxFeeBumpInnerSuccess(_)
  ));
  let Some((contract, function, args)) = diagnostic_events(meta).iter().find_map(function_call)
  else {
    return Ok(());
  };
  scratch.clear();
  args.write_xdr(&mut Limited::new(&mut *scratch, limits(usize::MAX)))?;
  totals.calls += 1;
  Row {
    sequence: header.ledger_seq,
    close_time: header.scp_value.close_time.0,
    fee_charged: pair.result.fee_charged,
    tx_hash: &pair.transaction_hash.0,
    contract,
    function,
    args: scratch,
  }
  .write(out);
  Ok(())
}

fn diagnostic_events(meta: &TransactionMeta) -> &[DiagnosticEvent] {
  match meta {
    TransactionMeta::V0(_) | TransactionMeta::V1(_) | TransactionMeta::V2(_) => &[],
    TransactionMeta::V3(meta) => match &meta.soroban_meta {
      Some(soroban) => &soroban.diagnostic_events,
      None => &[],
    },
    TransactionMeta::V4(meta) => match &meta.soroban_meta {
      Some(_) => &meta.diagnostic_events,
      None => &[],
    },
  }
}

fn function_call(event: &DiagnosticEvent) -> Option<(&[u8], &[u8], &ScVal)> {
  let ContractEventBody::V0(body) = &event.event.body;
  let [
    ScVal::Symbol(label),
    ScVal::Bytes(contract),
    ScVal::Symbol(function),
  ] = body.topics.as_slice()
  else {
    return None;
  };
  if label.0.as_slice() != b"fn_call" || contract.len() != 32 {
    return None;
  }
  Some((contract.as_slice(), function.0.as_slice(), &body.data))
}

pub fn transactions(batch: &LedgerCloseMetaBatch) -> usize {
  let count = |meta: &LedgerCloseMeta| match meta {
    LedgerCloseMeta::V0(ledger) => ledger.tx_processing.len(),
    LedgerCloseMeta::V1(ledger) => ledger.tx_processing.len(),
    LedgerCloseMeta::V2(ledger) => ledger.tx_processing.len(),
  };
  batch.ledger_close_metas.iter().map(count).sum()
}
