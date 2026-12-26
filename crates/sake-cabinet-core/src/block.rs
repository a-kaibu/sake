//! CFDATA の見出しと中身: 検査の数と展開。

use zlib_rs::{Inflate, InflateFlush, Status};

use crate::lzx::Lzx;

/// 出力の上限。
const MOST: u32 = 0x8000;

/// 見出しの cbData (圧縮後の大きさ)。
#[must_use]
pub fn packed(header: &[u8]) -> Option<u32> {
    let &[low, high] = header.get(4..6)? else { return None };
    Some(u32::from(u16::from_le_bytes([low, high])))
}

/// 見出しの cbUncomp (展開後の大きさ)。
#[must_use]
pub fn unpacked(header: &[u8]) -> Option<u32> {
    let &[low, high] = header.get(6..8)? else { return None };
    Some(u32::from(u16::from_le_bytes([low, high])))
}

/// CFDATA の検査の数。4 バイトずつの排他的論理和で、余りの 3 バイトは初めのバイトを上にする。
#[must_use]
pub fn checksum(bytes: &[u8], seed: u32) -> u32 {
    let mut sum = seed;
    let (words, tail) = bytes.as_chunks::<4>();
    for &word in words {
        sum ^= u32::from_le_bytes(word);
    }
    let rest = match *tail {
        [a, b, c] => u32::from_be_bytes([0, a, b, c]),
        [a, b] => u32::from_be_bytes([0, 0, a, b]),
        [a] => u32::from(a),
        _ => 0,
    };
    sum ^ rest
}

/// 見出し (検査の数・cbData・cbUncomp・予備) の検査の数が中身と合う。検査の数が 0 のブロックは確かめない。
#[must_use]
pub fn sum_matches(header: &[u8], data: &[u8]) -> bool {
    let Some((&[a, b, c, d], covered)) = header.split_first_chunk::<4>() else {
        return false;
    };
    let stored = u32::from_le_bytes([a, b, c, d]);
    stored == 0 || stored == checksum(covered, checksum(data, 0))
}

/// ブロックの展開の方式と、前のブロックから持ち越すもの。
#[derive(Debug)]
pub enum Unpacker<'a> {
    /// 圧縮しない。
    Stored,
    /// MSZIP。
    MsZip {
        /// 出力の置き場の今の中身 (一致が指す)。
        window: &'a [u8],
    },
    /// LZX。
    Lzx(&'a mut Lzx),
}

/// ブロックを展開する。展開後の大きさがちょうど `unpacked` でなければ `None`。
#[must_use]
pub fn expand(unpacker: Unpacker<'_>, data: &[u8], unpacked: u32) -> Option<Vec<u8>> {
    if unpacked > MOST {
        return None;
    }
    let size = usize::try_from(unpacked).ok()?;
    match unpacker {
        Unpacker::Stored => (data.len() == size).then(|| data.to_vec()),
        Unpacker::MsZip { window } => inflate(data.strip_prefix(b"CK")?, window, size),
        Unpacker::Lzx(lzx) => lzx.frame(data, size),
    }
}

/// 生の DEFLATE を `size` バイトに展開する。流れの終わりの後のバイトは読まない。
fn inflate(data: &[u8], window: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut stream = Inflate::new(false, 15);
    stream.set_dictionary(window).ok()?;
    let mut plain = vec![0; size];
    let status = stream.decompress(data, &mut plain, InflateFlush::Finish).ok()?;
    let made = usize::try_from(stream.total_out()).ok()?;
    (status == Status::StreamEnd && made == size).then_some(plain)
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
