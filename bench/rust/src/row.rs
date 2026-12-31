/// The top-level contract call of one transaction, as it lies in the ledger.
pub struct Row<'a> {
  pub sequence: u32,
  pub close_time: u64,
  pub fee_charged: i64,
  pub tx_hash: &'a [u8],
  pub contract: &'a [u8],
  pub function: &'a [u8],
  pub args: &'a [u8],
}

/// What a ledger holds besides its rows.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Totals {
  pub succeeded: u64,
  pub failed: u64,
  pub calls: u64,
}

impl Totals {
  pub fn count(&mut self, succeeded: bool) {
    if succeeded {
      self.succeeded += 1;
    } else {
      self.failed += 1;
    }
  }
}

impl Row<'_> {
  pub fn write(&self, out: &mut Vec<u8>) {
    out.extend_from_slice(&self.sequence.to_be_bytes());
    out.extend_from_slice(&self.close_time.to_be_bytes());
    out.extend_from_slice(&self.fee_charged.to_be_bytes());
    out.extend_from_slice(self.tx_hash);
    out.extend_from_slice(self.contract);
    out.extend_from_slice(&(self.function.len() as u32).to_be_bytes());
    out.extend_from_slice(self.function);
    out.extend_from_slice(&(self.args.len() as u32).to_be_bytes());
    out.extend_from_slice(self.args);
  }
}
