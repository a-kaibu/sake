//! sigcontext の後の記録の列。記録は番号 4 バイト、長さ 4 バイト、中身の順で、番号も長さも 0 の記録で終わる。

use sake_num::{Absent, OrAbsent as _};

use super::word;
use crate::signals::words;

/// 枠の中の記録の列のバイト数。
pub const RECORDS_LEN: usize = 4096;
/// 枠の外に続ける記録の列の上限 (256 KiB から rt_sigframe を引いた量)。
pub const EXTRA_MOST: u64 = 0x4_0000 - super::FRAME;
/// 浮動小数点のレジスタの記録の番号。
const FPSIMD: u32 = 0x4650_8001;
/// 失敗の症候の記録の番号。
const ESR: u32 = 0x4553_5201;
/// 記録の列が枠の外に続くことを示す記録の番号。
const EXTRA: u32 = 0x4558_5401;
/// 浮動小数点のレジスタの記録のバイト数。
const FPSIMD_LEN: usize = 528;
/// 同じ値を、記録の先頭の長さの欄の形で。
const FPSIMD_SIZE: u32 = 528;
/// 記録の先頭のバイト数。
const HEADER: usize = 8;
/// 終わりの記録が取るバイト数。
const TERMINATOR: usize = 16;

/// 浮動小数点のレジスタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Math {
    /// FPSR。
    pub status: u32,
    /// FPCR。
    pub control: u32,
    /// V0 から V31。
    pub vectors: [u128; 32],
}

/// 枠に書く記録の列。`syndrome` は、最後の失敗の症候 (失敗が無ければ `None`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Records {
    /// 浮動小数点のレジスタ。
    pub math: Math,
    /// ESR。
    pub syndrome: Option<u64>,
}

impl Records {
    /// 記録の列の並び。
    ///
    /// # 契約
    /// - 後: 浮動小数点、症候 (あれば)、終わりの順で、[`parse`] が同じ浮動小数点のレジスタを読む @test(records_read_back)
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = header(FPSIMD, FPSIMD_SIZE);
        out.extend(self.math.status.to_le_bytes());
        out.extend(self.math.control.to_le_bytes());
        out.extend(self.math.vectors.iter().flat_map(|vector| vector.to_le_bytes()));
        if let Some(syndrome) = self.syndrome {
            out.extend(header(ESR, 16));
            out.extend(words(&[syndrome]));
        }
        out.extend(header(0, 0));
        out
    }
}

/// 記録の先頭。
fn header(magic: u32, size: u32) -> Vec<u8> {
    magic.to_le_bytes().into_iter().chain(size.to_le_bytes()).collect()
}

/// 記録の列を読んだ結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parsed {
    /// 終わりまで読んだ。
    Done(Math),
    /// 列が番地 `at` からの `len` バイトに続く。
    Extended {
        /// 続きの番地。
        at: u64,
        /// 続きのバイト数。
        len: usize,
        /// ここまでで読んだ浮動小数点のレジスタ。
        math: Option<Math>,
    },
}

/// `area` の記録の列を読む。rt_sigreturn が受け付けない並びは `None`。
///
/// `at` は枠の中の列の番地で、続きの列を読むときは `None` (続きから、さらに続けることはできない)。`found` は
/// 前の列で読んだ浮動小数点のレジスタ。
///
/// # 契約
/// - 後: 浮動小数点のレジスタの記録が一つだけあり、知らない記録が無く、終わりの記録で終わるときだけ [`Parsed::Done`]
///   @test(records_read_back) @test(broken_records_are_refused) @test(records_continue_outside_the_frame)
#[must_use]
pub fn parse(area: &[u8], at: Option<u64>, found: Option<Math>) -> Option<Parsed> {
    let mut math = found;
    let mut offset = 0_usize;
    let mut extended = None;
    loop {
        let rest = area.get(offset..)?;
        let magic = u32::from_le_bytes(*rest.first_chunk::<4>()?);
        let size = usize::try_from(u32::from_le_bytes(*rest.get(4..)?.first_chunk::<4>()?)).ok()?;
        match magic {
            0 if size == 0 => break,
            FPSIMD if math.is_none() && size == FPSIMD_LEN => math = Some(read_math(rest.get(..FPSIMD_LEN)?)),
            ESR => {}
            EXTRA if extended.is_none() && size >= 32 => extended = Some(continuation(rest, size, at?.wrapping_add(u64::try_from(offset).ok()?))?),
            _ => return None,
        }
        if size < HEADER || size > rest.len() {
            return None;
        }
        offset = offset.checked_add(size)?;
    }
    match extended {
        Some((at, len)) => Some(Parsed::Extended { at, len, math }),
        None => math.map(Parsed::Done),
    }
}

/// 番地 `record_at` にある、続きを示す記録 `rest` (長さ `size`) の、続きの番地とバイト数。
fn continuation(rest: &[u8], size: usize, record_at: u64) -> Option<(u64, usize)> {
    let data = word(rest.get(..32)?, 8);
    let len = u64::from(u32::from_le_bytes(*rest.get(16..)?.first_chunk::<4>()?));
    // (記録の後には終わりの記録があり、続きはそのすぐ後から始まる)
    if word(rest.get(size..)?.get(..HEADER)?, 0) != 0 || rest.len().checked_sub(size)? < TERMINATOR {
        return None;
    }
    let next = record_at.wrapping_add(u64::try_from(size.checked_add(TERMINATOR)?).ok()?);
    if data != next || !data.is_multiple_of(16) || !len.is_multiple_of(16) || len > EXTRA_MOST {
        return None;
    }
    Some((data, usize::try_from(len).ok()?))
}

/// 浮動小数点のレジスタの記録 (528 バイト) の中身。
fn read_math(record: &[u8]) -> Math {
    let half = |at: usize| u32::from_le_bytes(*record.get(at..).and_then(<[u8]>::first_chunk).absent(Absent::PastEnd, &[0; 4]));
    let mut vectors = [0; 32];
    for (vector, at) in vectors.iter_mut().zip((16..).step_by(16)) {
        *vector = u128::from_le_bytes(*record.get(at..).and_then(<[u8]>::first_chunk).absent(Absent::PastEnd, &[0; 16]));
    }
    Math { status: half(8), control: half(12), vectors }
}
