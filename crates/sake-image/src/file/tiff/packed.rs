//! 帯の圧縮の解き方。

use crate::file::Unread;
use crate::file::inflate::inflate;

/// 帯の圧縮。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Compression {
    /// 圧縮しない。
    Stored,
    /// LZW。
    Lzw,
    /// zlib の流れ。
    Deflate,
    /// PackBits。
    PackBits,
}

impl Compression {
    /// 圧縮の札の値。
    ///
    /// # 契約
    /// - 拒む: ほかの圧縮は `Unmeasured` (Windows は札ごとに違う答え) @test(unmeasured_tiffs_are_not_read)
    /// - 後: 1・5・8・32946・32773 の圧縮 @test(strips_are_unpacked)
    pub(super) const fn of(value: u32) -> Result<Compression, Unread> {
        match value {
            1 => Ok(Compression::Stored),
            5 => Ok(Compression::Lzw),
            8 | 32946 => Ok(Compression::Deflate),
            32773 => Ok(Compression::PackBits),
            _ => Err(Unread::Unmeasured),
        }
    }

    /// 帯の中身 `data` を `need` バイトに解く。
    ///
    /// # 契約
    /// - 拒む: `need` バイトに足りないか壊れていれば `Unmeasured` @test(unmeasured_tiffs_are_not_read)
    /// - 後: ちょうど `need` バイト @test(strips_are_unpacked)
    pub(super) fn unpacked(self, data: &[u8], need: usize) -> Result<Vec<u8>, Unread> {
        let mut out = match self {
            Compression::Stored => data.get(..need).ok_or(Unread::Unmeasured)?.to_vec(),
            Compression::Lzw => lzw(data, need)?,
            Compression::Deflate => inflate(data, &[], need).data,
            Compression::PackBits => pack_bits(data, need),
        };
        if out.len() < need {
            return Err(Unread::Unmeasured);
        }
        out.truncate(need);
        Ok(out)
    }
}

/// PackBits を `need` バイトまで解く。
///
/// # 契約
/// - 後: 解けた所まで @test(strips_are_unpacked)
fn pack_bits(data: &[u8], need: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = data;
    while let Some((&head, after)) = rest.split_first() {
        if out.len() >= need {
            break;
        }
        rest = after;
        match head.cast_signed() {
            0.. => {
                let take = usize::from(head).saturating_add(1).min(rest.len());
                let (run, after) = rest.split_at(take);
                out.extend_from_slice(run);
                rest = after;
            }
            -128 => {}
            _ => {
                let Some((&byte, after)) = rest.split_first() else { break };
                let times = usize::from(head.wrapping_neg()).saturating_add(1);
                out.resize(out.len().saturating_add(times), byte);
                rest = after;
            }
        }
    }
    out
}

/// LZW の表を空にする符号。
const CLEAR: u16 = 256;
/// LZW の流れの終わりの符号。
const STOP: u16 = 257;
/// LZW の符号の一番長いビット数。
const WIDEST: u32 = 12;

/// TIFF の LZW (大きい桁から、表が一杯になる一つ前で符号が延びる) を `need` バイトまで解く。
///
/// # 契約
/// - 拒む: 表に無い符号は `Unmeasured` @test(unmeasured_tiffs_are_not_read)
/// - 後: 解けた所まで @test(strips_are_unpacked)
fn lzw(data: &[u8], need: usize) -> Result<Vec<u8>, Unread> {
    // 符号 258 からの、(前の符号, 足したバイト)。
    let mut table: Vec<(u16, u8)> = Vec::new();
    let mut out = Vec::new();
    let mut previous: Option<Vec<u8>> = None;
    let mut before = CLEAR;
    let mut bytes = data.iter();
    let (mut held, mut bits, mut width) = (0_u32, 0_u32, 9_u32);
    while out.len() < need {
        while bits < width {
            let Some(&byte) = bytes.next() else { return Ok(out) };
            held = held.wrapping_shl(8) | u32::from(byte);
            bits = bits.saturating_add(8);
        }
        bits = bits.saturating_sub(width);
        let mask = 1_u32.wrapping_shl(width).wrapping_sub(1);
        let code = u16::try_from(held.wrapping_shr(bits) & mask).map_err(|_| Unread::Unmeasured)?;
        if code == CLEAR {
            table.clear();
            previous = None;
            width = 9;
            continue;
        }
        if code == STOP {
            break;
        }
        let known = usize::from(STOP).saturating_add(1).saturating_add(table.len());
        let word = match &previous {
            // 次に表に入る符号は、前の列にその初めのバイトを足した列。
            Some(previous) if usize::from(code) == known => {
                let mut word = previous.clone();
                word.extend(previous.first());
                word
            }
            _ => spelled(&table, code)?,
        };
        if previous.is_some() {
            let first = *word.first().ok_or(Unread::Unmeasured)?;
            table.push((before, first));
            let next = usize::from(STOP).saturating_add(1).saturating_add(table.len());
            if width < WIDEST && next.saturating_add(1) >= 1_usize.wrapping_shl(width) {
                width = width.saturating_add(1);
            }
        }
        out.extend_from_slice(&word);
        previous = Some(word);
        before = code;
    }
    Ok(out)
}

/// 符号 `code` の指すバイトの列。
///
/// # 契約
/// - 拒む: 表に無い符号は `Unmeasured` @test(unmeasured_tiffs_are_not_read)
/// - 後: 初めから順のバイト @test(strips_are_unpacked)
fn spelled(table: &[(u16, u8)], code: u16) -> Result<Vec<u8>, Unread> {
    let mut word = Vec::new();
    let mut code = code;
    while code > STOP {
        let at = usize::from(code.saturating_sub(STOP).saturating_sub(1));
        let &(before, byte) = table.get(at).ok_or(Unread::Unmeasured)?;
        // 前の符号は表の前の方を指すので、必ず終わる。
        if before >= code {
            return Err(Unread::Unmeasured);
        }
        word.push(byte);
        code = before;
    }
    if code >= CLEAR {
        return Err(Unread::Unmeasured);
    }
    word.push(u8::try_from(code).map_err(|_| Unread::Unmeasured)?);
    word.reverse();
    Ok(word)
}
