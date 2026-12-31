//! ゲストのバイト列と UTF-16 の列を、指定された長さまたは終わりの 0 まで読む。変換の出力を書く。

use sake_num::Clamped;
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Short, Va};
use sake_winapi::step::Halt;

use super::{Conversions, refused};
use crate::cases::Kernel32Case;
use crate::codepage::room;
use crate::counts::Tally;

/// 入力の長さ (`-1` は終わりの 0 まで、終わりの 0 を含む)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Length {
    /// 終わりの 0 まで (終わりの 0 を含む)。
    Terminated,
    /// この数だけ。
    Counted(u32),
}

/// 入力の長さの引数。0 は呼ぶ側で誤りにしてある。
///
/// # 契約
/// - 前: `value` は 0 でない @caller
/// - 拒む: -1 より小さい長さは `Unsupported`
/// - 後: -1 は終わりの 0 まで、正の数はその数 @test(sake::guests cp932::the_default_host_matches_windows)
///
/// # Errors
/// -1 より小さい長さは扱わない使い方。
pub fn length(value: u32) -> Result<Length, Halt> {
    match value.cast_signed() {
        -1 => Ok(Length::Terminated),
        count if count > 0 => Ok(Length::Counted(value)),
        _ => Err(refused(Kernel32Case::InputLengthBelowMinus1)),
    }
}

/// 触れられないメモリは `None`。
fn readable<T>(read: Result<T, Halt>) -> Result<Option<T>, Halt> {
    match read {
        Ok(value) => Ok(Some(value)),
        Err(Halt::Fault(_)) => Ok(None),
        Err(other @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_))) => Err(other),
    }
}

/// ゲストのバイト列 (終わりの 0 まで読むなら、終わりの 0 を含む)。読めなければ `None`。
///
/// # 契約
/// - 後: `len` のバイト (-1 なら終わりの 0 を含む) @test(sake::guests cp932::the_default_host_matches_windows) @test(reading_follows_the_length)
///
/// # Errors
/// kome の失敗。
pub fn read_bytes(mut guest: Guest<'_>, at: Va, len: Length) -> Result<Option<Short<u8>>, Halt> {
    match len {
        Length::Counted(count) => readable(guest.short_vec(at, sake_mem::guest::host_len(count))),
        Length::Terminated => Ok(readable(guest.short_string(at))?.flatten().map(|mut bytes| {
            bytes.push(0);
            bytes
        })),
    }
}

/// ゲストの UTF-16 の列 (終わりの 0 まで読むなら、終わりの 0 を含む)。読めなければ `None`。
///
/// # 契約
/// - 後: `len` の UTF-16 (-1 なら終わりの 0 を含む) @test(sake::guests cp932::the_default_host_matches_windows) @test(reading_follows_the_length)
///
/// # Errors
/// kome の失敗。
pub fn read_units(mut guest: Guest<'_>, at: Va, len: Length) -> Result<Option<Short<u16>>, Halt> {
    match len {
        Length::Counted(count) => {
            let bytes = readable(guest.short_vec(at, sake_mem::guest::host_len(count).saturating_mul(2)))?;
            Ok(bytes.map(|bytes| bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect()))
        }
        Length::Terminated => Ok(readable(guest.short_wide_string(at))?.flatten().map(|mut units| {
            units.push(0);
            units
        })),
    }
}

/// 変換の入力のバイト列と、出力の入れ物の大きさ (`None` は大きさを問う)。
pub(super) fn multi_byte_input(state: &mut dyn Conversions, (text, text_len, wide_len): (Va, DataLength, DataLength)) -> Result<(Short<u8>, Option<usize>), Halt> {
    let Some(bytes) = read_bytes(state.guest(), text, length(text_len.0)?)? else { return Err(refused(Kernel32Case::UnreadableWritableMemory)) };
    Ok((bytes, room(wide_len.0).map_err(refused)?))
}

/// 変換の入力の UTF-16 の列と、出力の入れ物の大きさ (`None` は大きさを問う)。
pub(super) fn wide_input(state: &mut dyn Conversions, (wide, wide_len, text_len): (Va, DataLength, DataLength)) -> Result<(Short<u16>, Option<usize>), Halt> {
    let Some(units) = read_units(state.guest(), wide, length(wide_len.0)?)? else { return Err(refused(Kernel32Case::UnreadableWritableMemory)) };
    Ok((units, room(text_len.0).map_err(refused)?))
}

/// 書いた (問われた) 単位の数。
pub(super) fn count(written: usize) -> Result<u32, Halt> {
    u32::try_from(written).map_err(|_| refused(Kernel32Case::ConversionOver4GiB))
}

/// 入力と重ならないことを確かめて出力を書く。
pub(super) fn write_text(guest: &mut Guest<'_>, input: (Va, usize), at: Va, data: &[u8]) -> Result<(), Halt> {
    overlap(input, (at, data.len()))?;
    write_out(guest, at.get(), data)
}

/// `at` へ書く。書けなければ扱わない使い方。
pub(super) fn write_out(guest: &mut Guest<'_>, at: u32, data: &[u8]) -> Result<(), Halt> {
    match readable(guest.write(Va::new(at), data))? {
        Some(()) => Ok(()),
        None => Err(refused(Kernel32Case::UnreadableWritableMemory)),
    }
}

/// 入力と出力の入れ物が重なれば止める (実機の結果は測っていない)。
///
/// # 契約
/// - 拒む: 二つの範囲が重なれば `Unsupported`
/// - 後: 重ならない @test(sake::guests cp932::the_default_host_matches_windows)
fn overlap((input, input_len): (Va, usize), (output, output_len): (Va, usize)) -> Result<(), Halt> {
    let span = |start: Va, len: usize| (u64::from(start.get()), Tally { sum: u64::from(start.get()), more: u64::clamped(len) }.total());
    let ((a, b), (c, d)) = (span(input, input_len), span(output, output_len));
    if a < d && c < b {
        return Err(refused(Kernel32Case::OverlappingInOut));
    }
    Ok(())
}
