//! Numbers and bytes as the other side of the bridge writes them: big-endian,
//! and every run of bytes behind its length, padded to four.

/// A call that does not follow the layout.
#[derive(Debug)]
pub struct Short;

pub struct Reader<'a> {
  left: &'a [u8],
}

impl<'a> Reader<'a> {
  pub fn new(bytes: &'a [u8]) -> Self {
    Self { left: bytes }
  }

  fn take(&mut self, n: usize) -> Result<&'a [u8], Short> {
    let (head, tail) = self.left.split_at_checked(n).ok_or(Short)?;
    self.left = tail;
    Ok(head)
  }

  pub fn array<const N: usize>(&mut self) -> Result<[u8; N], Short> {
    self.take(N)?.try_into().map_err(|_| Short)
  }

  pub fn u32(&mut self) -> Result<u32, Short> {
    Ok(u32::from_be_bytes(self.array()?))
  }

  pub fn u64(&mut self) -> Result<u64, Short> {
    Ok(u64::from_be_bytes(self.array()?))
  }

  pub fn i64(&mut self) -> Result<i64, Short> {
    Ok(i64::from_be_bytes(self.array()?))
  }

  pub fn bytes(&mut self) -> Result<&'a [u8], Short> {
    let n = self.u32()? as usize;
    let bytes = self.take(n)?;
    self.take(n.wrapping_neg() % 4)?;
    Ok(bytes)
  }

  pub fn list<T>(
    &mut self,
    mut item: impl FnMut(&mut Self) -> Result<T, Short>,
  ) -> Result<Vec<T>, Short> {
    let n = self.u32()?;
    (0..n).map(|_| item(self)).collect()
  }

  pub fn end(&self) -> Result<(), Short> {
    if self.left.is_empty() {
      Ok(())
    } else {
      Err(Short)
    }
  }
}

pub fn put_u32(out: &mut Vec<u8>, x: u32) {
  out.extend_from_slice(&x.to_be_bytes());
}

pub fn put_u64(out: &mut Vec<u8>, x: u64) {
  out.extend_from_slice(&x.to_be_bytes());
}

pub fn put_i64(out: &mut Vec<u8>, x: i64) {
  out.extend_from_slice(&x.to_be_bytes());
}

pub fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
  put_u32(out, bytes.len() as u32);
  out.extend_from_slice(bytes);
  out.resize(out.len().next_multiple_of(4), 0);
}

pub fn put_list(out: &mut Vec<u8>, items: &[Vec<u8>]) {
  put_u32(out, items.len() as u32);
  for item in items {
    put_bytes(out, item);
  }
}
