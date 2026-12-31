mod official;
mod row;
mod twin;

use std::error::Error;
use std::fs;
use std::hint::black_box;
use std::io::Read;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use mimalloc::MiMalloc;
use sha2::{Digest, Sha256};

#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

type Outcome<T> = Result<T, Box<dyn Error + Send + Sync>>;

// far above the largest ledger, low enough to stop a file that unpacks forever
const MOST_BYTES: usize = 536_870_912;

struct Ledger {
  name: String,
  packed: Vec<u8>,
  raw: Vec<u8>,
}

fn main() -> Outcome<()> {
  let args: Vec<String> = std::env::args().skip(1).collect();
  match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
    ["verify", paths @ ..] if !paths.is_empty() => verify(&load(paths)?),
    ["damage", count, paths @ ..] if !paths.is_empty() => {
      damage(count.parse()?, &load(paths)?);
      Ok(())
    }
    ["time", decoder, workload, rounds, paths @ ..] if !paths.is_empty() => {
      let ledgers = load(paths)?;
      let mut buffers = Buffers::new()?;
      for _ in 0..rounds.parse()? {
        let (time, sum) = round(decoder, workload, &ledgers, &mut buffers)?;
        println!("{} {sum}", time.as_nanos());
      }
      Ok(())
    }
    _ => Err("usage: bench-rust verify FILE... | damage COUNT FILE... | time twin|official WORKLOAD ROUNDS FILE...".into()),
  }
}

fn load(paths: &[&str]) -> Outcome<Vec<Ledger>> {
  paths
    .iter()
    .map(|path| {
      let packed = fs::read(path)?;
      let raw = zstd::decode_all(packed.as_slice())?;
      Ok(Ledger {
        name: path.to_string(),
        packed,
        raw,
      })
    })
    .collect()
}

/// Proves that both decoders give back the same bytes, and that all ways to
/// the rows agree.
fn verify(ledgers: &[Ledger]) -> Outcome<()> {
  let (mut scratch, mut again) = (Vec::new(), Vec::new());
  let (mut rows, mut twin_rows, mut skimmed) = (Vec::new(), Vec::new(), Vec::new());
  let mut calls = 0;
  for Ledger { name, raw, .. } in ledgers {
    let batch = official::decode(raw)?;
    again.clear();
    official::encode(&batch, &mut again)?;
    let totals = official::extract(&batch, &mut scratch, &mut rows)?;
    let mut same = again == *raw;

    let batch =
      twin::LedgerCloseMetaBatch::decode(raw).map_err(|error| format!("{name}: {error:?}"))?;
    again.clear();
    batch
      .write(&mut again)
      .map_err(|error| format!("{name}: {error:?}"))?;
    same &= again == *raw;
    same &= twin::extract(&batch, &mut scratch, &mut twin_rows) == Ok(totals);
    same &= twin::skim(raw, &mut skimmed) == Ok(totals);
    if !same {
      return Err(format!("{name}: encoding or totals differ").into());
    }
    calls += totals.calls;
  }
  if rows != twin_rows || rows != skimmed {
    return Err("the rows differ".into());
  }
  let hash: String = Sha256::digest(&rows)
    .iter()
    .map(|byte| format!("{byte:02x}"))
    .collect();
  let packed: usize = ledgers.iter().map(|ledger| ledger.packed.len()).sum();
  let raw: usize = ledgers.iter().map(|ledger| ledger.raw.len()).sum();
  println!(
    "ledgers {}\npacked {packed}\nraw {raw}\ncalls {calls}\nrows {hash}",
    ledgers.len()
  );
  Ok(())
}

/// Damages every ledger `count` times, always in the same places, and sums up
/// what the decoders and the walker made of it.
fn damage(count: usize, ledgers: &[Ledger]) {
  let (mut state, mut decoded, mut walked) = (0, 0, 0);
  let (mut flags, mut differ) = (0, 0);
  let (mut decoded_hash, mut walked_hash) = (0, 0);
  let mut rows = Vec::new();
  for ledger in ledgers {
    let mut bytes = ledger.raw.clone();
    for _ in 0..count {
      let how = random(&mut state) % 3;
      let at = random(&mut state) as usize % (bytes.len() / 4) * 4;
      let value = random(&mut state);
      let word: [u8; 4] = bytes[at..at + 4].try_into().unwrap();
      let end = if how == 0 { at } else { bytes.len() };
      if how == 1 {
        bytes[at..at + 4].copy_from_slice(&((value % 40) as u32).to_be_bytes());
      }
      if how == 2 {
        let flipped = u32::from_be_bytes(word) ^ (1 << (value % 32));
        bytes[at..at + 4].copy_from_slice(&flipped.to_be_bytes());
      }
      let outcome = twin::LedgerCloseMetaBatch::decode(&bytes[..end]).map(|_| ());
      decoded += u64::from(outcome.is_ok());
      match (outcome, official::decode(&bytes[..end])) {
        // the official crate takes a flag that is neither 0 nor 1 for false
        (Err(twin::Error::Flag), Ok(_)) => flags += 1,
        (mine, theirs) => differ += u64::from(mine.is_ok() != theirs.is_ok()),
      }
      decoded_hash = mix(decoded_hash, error_code(outcome));
      rows.clear();
      let outcome = twin::skim(&bytes[..end], &mut rows).map(|_| ());
      walked += u64::from(outcome.is_ok());
      walked_hash = mix(mix(walked_hash, error_code(outcome)), rows.len() as u64);
      bytes[at..at + 4].copy_from_slice(&word);
    }
  }
  println!(
    "damaged {}\ndecoded {decoded} {decoded_hash}\nwalked {walked} {walked_hash}",
    count * ledgers.len()
  );
  eprintln!("the official crate let {flags} wrong flags pass and disagreed {differ} times");
}

fn error_code(outcome: Result<(), twin::Error>) -> u64 {
  match outcome {
    Ok(()) => 0,
    Err(twin::Error::End) => 1,
    Err(twin::Error::Trailing) => 2,
    Err(twin::Error::Length) => 3,
    Err(twin::Error::Flag) => 4,
    Err(twin::Error::Value) => 5,
    Err(twin::Error::Padding) => 6,
    Err(twin::Error::Depth) => 7,
  }
}

/// The splitmix64 generator, which is short enough to write the same in any language.
fn random(state: &mut u64) -> u64 {
  *state = state.wrapping_add(0x9E3779B97F4A7C15);
  let z = (*state ^ (*state >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
  let z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
  z ^ (z >> 31)
}

fn mix(hash: u64, value: u64) -> u64 {
  (hash ^ value).wrapping_mul(0x100000001B3).wrapping_add(1)
}

/// Buffers that every round uses again.
struct Buffers {
  zstd: zstd::bulk::Decompressor<'static>,
  raw: Vec<u8>,
  args: Vec<u8>,
  rows: Vec<u8>,
}

impl Buffers {
  fn new() -> Outcome<Self> {
    Ok(Self {
      zstd: zstd::bulk::Decompressor::new()?,
      raw: Vec::new(),
      args: Vec::new(),
      rows: Vec::new(),
    })
  }
}

fn round(
  decoder: &str,
  workload: &str,
  ledgers: &[Ledger],
  buffers: &mut Buffers,
) -> Outcome<(Duration, usize)> {
  let start = Instant::now();
  let mut sum = 0;
  match (decoder, workload) {
    ("twin", "inflate") => {
      for ledger in ledgers {
        sum += inflate(&ledger.packed, buffers)?;
      }
    }
    ("official", "inflate") => {
      for ledger in ledgers {
        sum += inflate_stream(&ledger.packed)?.len();
      }
    }
    ("twin", "decode") => {
      for ledger in ledgers {
        sum += twin::transactions(&black_box(twin::LedgerCloseMetaBatch::decode(&ledger.raw)?));
      }
    }
    ("official", "decode") => {
      for ledger in ledgers {
        sum += official::transactions(&black_box(official::decode(&ledger.raw)?));
      }
    }
    ("twin", "encode") => {
      let mut time = Duration::ZERO;
      for ledger in ledgers {
        let batch = twin::LedgerCloseMetaBatch::decode(&ledger.raw)?;
        let start = Instant::now();
        buffers.raw.clear();
        batch.write(&mut buffers.raw)?;
        time += start.elapsed();
        sum += buffers.raw.len() + twin::transactions(&batch);
      }
      return Ok((time, sum));
    }
    ("official", "encode") => {
      let mut time = Duration::ZERO;
      for ledger in ledgers {
        let batch = official::decode(&ledger.raw)?;
        let start = Instant::now();
        buffers.raw.clear();
        official::encode(&batch, &mut buffers.raw)?;
        time += start.elapsed();
        sum += buffers.raw.len() + official::transactions(&batch);
      }
      return Ok((time, sum));
    }
    ("twin", "extract") => {
      for ledger in ledgers {
        let batch = twin::LedgerCloseMetaBatch::decode(&ledger.raw)?;
        buffers.rows.clear();
        twin::extract(&batch, &mut buffers.args, &mut buffers.rows)?;
        sum += buffers.rows.len();
      }
    }
    ("official", "extract") => {
      for ledger in ledgers {
        let batch = official::decode(&ledger.raw)?;
        buffers.rows.clear();
        official::extract(&batch, &mut buffers.args, &mut buffers.rows)?;
        sum += buffers.rows.len();
      }
    }
    ("twin", "skim") => {
      for ledger in ledgers {
        buffers.rows.clear();
        twin::skim(&ledger.raw, &mut buffers.rows)?;
        sum += buffers.rows.len();
      }
    }
    ("twin", "index") => {
      for ledger in ledgers {
        sum += index_twin(&ledger.packed, buffers)?;
      }
    }
    ("official", "index") => {
      for ledger in ledgers {
        sum += index_official(&ledger.packed, buffers)?;
      }
    }
    ("twin", "index-all-cores") => sum = on_all_cores(ledgers, index_twin)?,
    ("official", "index-all-cores") => sum = on_all_cores(ledgers, index_official)?,
    _ => return Err(format!("{decoder} has no workload {workload}").into()),
  }
  Ok((start.elapsed(), sum))
}

/// The fastest way of the C library: one call, into a buffer that is large enough.
fn inflate(packed: &[u8], buffers: &mut Buffers) -> Outcome<usize> {
  loop {
    match buffers.zstd.decompress_to_buffer(packed, &mut buffers.raw) {
      Ok(len) => return Ok(len),
      Err(error) if buffers.raw.capacity() >= MOST_BYTES => return Err(error.into()),
      Err(_) => buffers.raw = Vec::with_capacity((buffers.raw.capacity() * 2).max(16 << 20)),
    }
  }
}

/// The usual way: a stream into a new buffer.
fn inflate_stream(packed: &[u8]) -> Outcome<Vec<u8>> {
  let mut raw = Vec::new();
  zstd::stream::read::Decoder::new(packed)?
    .take(MOST_BYTES as u64)
    .read_to_end(&mut raw)?;
  Ok(raw)
}

fn index_twin(packed: &[u8], buffers: &mut Buffers) -> Outcome<usize> {
  inflate(packed, buffers)?;
  buffers.rows.clear();
  twin::skim(&buffers.raw, &mut buffers.rows)?;
  Ok(buffers.rows.len())
}

fn index_official(packed: &[u8], buffers: &mut Buffers) -> Outcome<usize> {
  let batch = official::decode(&inflate_stream(packed)?)?;
  buffers.rows.clear();
  official::extract(&batch, &mut buffers.args, &mut buffers.rows)?;
  Ok(buffers.rows.len())
}

fn on_all_cores(
  ledgers: &[Ledger],
  index: fn(&[u8], &mut Buffers) -> Outcome<usize>,
) -> Outcome<usize> {
  let next = AtomicUsize::new(0);
  let work = || {
    let (mut buffers, mut sum) = (Buffers::new()?, 0);
    while let Some(ledger) = ledgers.get(next.fetch_add(1, Ordering::Relaxed)) {
      sum += index(&ledger.packed, &mut buffers)?;
    }
    Ok(sum)
  };
  std::thread::scope(|scope| {
    let threads: Vec<_> = (0..std::thread::available_parallelism()?.get())
      .map(|_| {
        std::thread::Builder::new()
          .stack_size(8 << 20)
          .spawn_scoped(scope, work)
      })
      .collect::<Result<_, _>>()?;
    threads
      .into_iter()
      .map(|thread| thread.join().unwrap())
      .sum()
  })
}
