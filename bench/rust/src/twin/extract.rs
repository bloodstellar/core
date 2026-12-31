use super::*;
use crate::row::{Row, Totals};

pub fn extract(
  batch: &LedgerCloseMetaBatch,
  scratch: &mut Vec<u8>,
  out: &mut Vec<u8>,
) -> Result<Totals, Error> {
  let mut totals = Totals::default();
  for meta in &batch.ledger_close_metas {
    match meta {
      LedgerCloseMeta::V0(ledger) => {
        for tx in &ledger.tx_processing {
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
        for tx in &ledger.tx_processing {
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
        for tx in &ledger.tx_processing {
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
  let events = match meta {
    TransactionMeta::V3(meta) => match &meta.soroban_meta {
      Some(soroban) => &soroban.diagnostic_events,
      None => return Ok(()),
    },
    TransactionMeta::V4(meta) if meta.soroban_meta.is_some() => &meta.diagnostic_events,
    _ => return Ok(()),
  };
  for event in events {
    let ContractEventBody::V0(body) = &event.event.body;
    let [
      ScVal::Symbol(label),
      ScVal::Bytes(contract),
      ScVal::Symbol(function),
    ] = body.topics.as_slice()
    else {
      continue;
    };
    if label != b"fn_call" || contract.len() != 32 {
      continue;
    }
    scratch.clear();
    body.data.write(scratch)?;
    totals.calls += 1;
    Row {
      sequence: header.ledger_seq,
      close_time: header.scp_value.close_time,
      fee_charged: pair.result.fee_charged,
      tx_hash: &pair.transaction_hash,
      contract,
      function,
      args: scratch,
    }
    .write(out);
    return Ok(());
  }
  Ok(())
}

pub fn transactions(batch: &LedgerCloseMetaBatch) -> usize {
  let count = |meta: &LedgerCloseMeta| match meta {
    LedgerCloseMeta::V0(ledger) => ledger.tx_processing.len(),
    LedgerCloseMeta::V1(ledger) => ledger.tx_processing.len(),
    LedgerCloseMeta::V2(ledger) => ledger.tx_processing.len(),
  };
  batch.ledger_close_metas.iter().map(count).sum()
}
