//! The same decoder as the Blood package stellar.xdr, step by step, in Rust.

mod extract;
mod skim;
#[allow(clippy::all, dead_code)]
#[rustfmt::skip]
mod types;

pub use extract::{extract, transactions};
pub use skim::skim;
pub use types::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
  End,
  Trailing,
  Length,
  Flag,
  Value,
  Padding,
  Depth,
}

impl std::fmt::Display for Error {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    write!(f, "bad XDR: {self:?}")
  }
}

impl std::error::Error for Error {}

const MAX_DEPTH: usize = 500;
const NO_LIMIT: usize = 4_294_967_295;

#[inline(always)]
fn take<'a>(src: &'a [u8], at: &mut usize, n: usize) -> Result<&'a [u8], Error> {
  let from = *at;
  if n > src.len() - from {
    return Err(Error::End);
  }
  *at = from + n;
  Ok(&src[from..from + n])
}

#[inline(always)]
fn advance(src: &[u8], at: &mut usize, n: usize) -> Result<(), Error> {
  if n > src.len() - *at {
    return Err(Error::End);
  }
  *at += n;
  Ok(())
}

#[inline(always)]
fn load<const N: usize>(b: &[u8], at: usize) -> [u8; N] {
  b[at..at + N].try_into().unwrap()
}

#[inline(always)]
fn load_i32(b: &[u8], at: usize) -> i32 {
  i32::from_be_bytes(load(b, at))
}

#[inline(always)]
fn load_u32(b: &[u8], at: usize) -> u32 {
  u32::from_be_bytes(load(b, at))
}

#[inline(always)]
fn load_i64(b: &[u8], at: usize) -> i64 {
  i64::from_be_bytes(load(b, at))
}

#[inline(always)]
fn load_u64(b: &[u8], at: usize) -> u64 {
  u64::from_be_bytes(load(b, at))
}

#[inline(always)]
fn load_bool(b: &[u8], at: usize) -> Result<bool, Error> {
  match load_u32(b, at) {
    0 => Ok(false),
    1 => Ok(true),
    _ => Err(Error::Flag),
  }
}

#[inline(always)]
fn load_array4(b: &[u8], at: usize) -> [u8; 4] {
  load(b, at)
}

#[inline(always)]
fn load_array12(b: &[u8], at: usize) -> [u8; 12] {
  load(b, at)
}

#[inline(always)]
fn load_array16(b: &[u8], at: usize) -> [u8; 16] {
  load(b, at)
}

#[inline(always)]
fn load_array32(b: &[u8], at: usize) -> [u8; 32] {
  load(b, at)
}

#[inline(always)]
fn read_i32(src: &[u8], at: &mut usize) -> Result<i32, Error> {
  Ok(load_i32(take(src, at, 4)?, 0))
}

#[inline(always)]
fn read_u32(src: &[u8], at: &mut usize) -> Result<u32, Error> {
  Ok(load_u32(take(src, at, 4)?, 0))
}

#[inline(always)]
fn read_i64(src: &[u8], at: &mut usize) -> Result<i64, Error> {
  Ok(load_i64(take(src, at, 8)?, 0))
}

#[inline(always)]
fn read_u64(src: &[u8], at: &mut usize) -> Result<u64, Error> {
  Ok(load_u64(take(src, at, 8)?, 0))
}

#[inline(always)]
fn read_bool(src: &[u8], at: &mut usize) -> Result<bool, Error> {
  load_bool(take(src, at, 4)?, 0)
}

#[inline(always)]
fn read_array4(src: &[u8], at: &mut usize) -> Result<[u8; 4], Error> {
  Ok(load(take(src, at, 4)?, 0))
}

#[inline(always)]
fn read_array12(src: &[u8], at: &mut usize) -> Result<[u8; 12], Error> {
  Ok(load(take(src, at, 12)?, 0))
}

#[inline(always)]
fn read_array16(src: &[u8], at: &mut usize) -> Result<[u8; 16], Error> {
  Ok(load(take(src, at, 16)?, 0))
}

#[inline(always)]
fn read_array32(src: &[u8], at: &mut usize) -> Result<[u8; 32], Error> {
  Ok(load(take(src, at, 32)?, 0))
}

#[inline(always)]
fn read_count(src: &[u8], at: &mut usize, most: usize, least: usize) -> Result<usize, Error> {
  let n = read_u32(src, at)? as usize;
  if n > most {
    return Err(Error::Length);
  }
  if n * least > src.len() - *at {
    return Err(Error::End);
  }
  Ok(n)
}

#[inline(always)]
fn take_bytes<'a>(src: &'a [u8], at: &mut usize, most: usize) -> Result<&'a [u8], Error> {
  let n = read_u32(src, at)? as usize;
  if n > most {
    return Err(Error::Length);
  }
  let from = *at;
  let whole = (n + 3) & !3;
  advance(src, at, whole)?;
  if src[from + n..from + whole].iter().any(|&byte| byte != 0) {
    return Err(Error::Padding);
  }
  Ok(&src[from..from + n])
}

fn read_bytes(src: &[u8], at: &mut usize, most: usize) -> Result<Vec<u8>, Error> {
  Ok(take_bytes(src, at, most)?.to_vec())
}

#[inline(always)]
fn skip_bytes(src: &[u8], at: &mut usize, most: usize) -> Result<(), Error> {
  let n = read_u32(src, at)? as usize;
  if n > most {
    return Err(Error::Length);
  }
  advance(src, at, (n + 3) & !3)
}

#[inline(always)]
fn skip_items(src: &[u8], at: &mut usize, most: usize, size: usize) -> Result<(), Error> {
  let n = read_u32(src, at)? as usize;
  if n > most {
    return Err(Error::Length);
  }
  advance(src, at, n * size)
}

#[inline(always)]
fn put_i32(out: &mut Vec<u8>, x: i32) {
  out.extend_from_slice(&x.to_be_bytes());
}

#[inline(always)]
fn put_u32(out: &mut Vec<u8>, x: u32) {
  out.extend_from_slice(&x.to_be_bytes());
}

#[inline(always)]
fn put_i64(out: &mut Vec<u8>, x: i64) {
  out.extend_from_slice(&x.to_be_bytes());
}

#[inline(always)]
fn put_u64(out: &mut Vec<u8>, x: u64) {
  out.extend_from_slice(&x.to_be_bytes());
}

#[inline(always)]
fn put_bool(out: &mut Vec<u8>, x: bool) {
  put_u32(out, x.into());
}

#[inline(always)]
fn put_array(out: &mut Vec<u8>, bytes: &[u8]) {
  out.extend_from_slice(bytes);
}

#[inline(always)]
fn put_count(out: &mut Vec<u8>, n: usize, most: usize) -> Result<(), Error> {
  if n > most {
    return Err(Error::Length);
  }
  put_u32(out, n as u32);
  Ok(())
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8], most: usize) -> Result<(), Error> {
  put_count(out, bytes.len(), most)?;
  out.extend_from_slice(bytes);
  out.extend_from_slice(&[0; 3][..(4 - bytes.len() % 4) % 4]);
  Ok(())
}
