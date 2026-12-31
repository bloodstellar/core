//! What a contract is called with, and what comes back.

use crate::bytes::{put_bytes, put_i64, put_list, put_u32, put_u64, Reader, Short};

/// One entry of the footprint, in its order. There is nothing behind a key
/// whose entry is empty, and no lifetime behind one that nobody pays rent for.
pub struct Held<'a> {
  pub entry: &'a [u8],
  pub name: [u8; 32],
  pub live_until: u32,
  pub size_for_rent: u32,
}

pub struct Rent {
  pub per_kb: i64,
  pub write_per_kb: i64,
  pub per_write: i64,
  pub persistent_rate: i64,
  pub temporary_rate: i64,
}

pub struct Call<'a> {
  pub version: u32,
  pub sequence: u32,
  pub time: u64,
  pub network: [u8; 32],
  pub base_reserve: u32,
  pub min_temporary_ttl: u32,
  pub min_persistent_ttl: u32,
  pub max_ttl: u32,
  pub instructions: u32,
  pub memory: u32,
  pub work_prices: &'a [u8],
  pub memory_prices: &'a [u8],
  pub rent: Rent,
  pub seed: [u8; 32],
  pub source: &'a [u8],
  pub function: &'a [u8],
  pub resources: &'a [u8],
  pub auth: Vec<&'a [u8]>,
  /// Which of the writable entries just came back from the archive.
  pub restored: Vec<u32>,
  pub held: Vec<Held<'a>>,
}

impl<'a> Call<'a> {
  pub fn read(bytes: &'a [u8]) -> Result<Self, Short> {
    let mut r = Reader::new(bytes);
    let call = Self::read_from(&mut r)?;
    r.end()?;
    Ok(call)
  }

  pub fn read_from(r: &mut Reader<'a>) -> Result<Self, Short> {
    Ok(Self {
      version: r.u32()?,
      sequence: r.u32()?,
      time: r.u64()?,
      network: r.array()?,
      base_reserve: r.u32()?,
      min_temporary_ttl: r.u32()?,
      min_persistent_ttl: r.u32()?,
      max_ttl: r.u32()?,
      instructions: r.u32()?,
      memory: r.u32()?,
      work_prices: r.bytes()?,
      memory_prices: r.bytes()?,
      rent: Rent {
        per_kb: r.i64()?,
        write_per_kb: r.i64()?,
        per_write: r.i64()?,
        persistent_rate: r.i64()?,
        temporary_rate: r.i64()?,
      },
      seed: r.array()?,
      source: r.bytes()?,
      function: r.bytes()?,
      resources: r.bytes()?,
      auth: r.list(|r| r.bytes())?,
      restored: r.list(|r| r.u32())?,
      held: r.list(|r| {
        Ok(Held {
          entry: r.bytes()?,
          name: r.array()?,
          live_until: r.u32()?,
          size_for_rent: r.u32()?,
        })
      })?,
    })
  }
}

/// How a call ended.
pub enum End {
  Good {
    value: Vec<u8>,
    /// Entries that are new or changed, and new lifetimes. Whatever the
    /// contract could write and is not among them is gone.
    entries: Vec<Vec<u8>>,
    events: Vec<Vec<u8>>,
    rent_fee: i64,
  },
  /// The contract or whoever called it went wrong.
  Failed,
  /// The host itself went wrong.
  Broken,
}

pub struct Answer {
  pub end: End,
  pub instructions: u64,
  pub memory: u64,
  /// For people. Nothing depends on it.
  pub note: String,
}

impl Answer {
  pub fn broken(note: String) -> Self {
    Self {
      end: End::Broken,
      instructions: 0,
      memory: 0,
      note,
    }
  }

  pub fn write(&self) -> Vec<u8> {
    let mut out = Vec::new();
    let kind = match self.end {
      End::Good { .. } => 0,
      End::Failed => 1,
      End::Broken => 2,
    };
    put_u32(&mut out, kind);
    put_u64(&mut out, self.instructions);
    put_u64(&mut out, self.memory);
    put_bytes(&mut out, self.note.as_bytes());
    if let End::Good {
      value,
      entries,
      events,
      rent_fee,
    } = &self.end
    {
      put_bytes(&mut out, value);
      put_list(&mut out, entries);
      put_list(&mut out, events);
      put_i64(&mut out, *rent_fee);
    }
    out
  }
}
