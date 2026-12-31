//! ゲストの文字列を内のバイトへ読み、内のバイトをゲストへ書く。

use sake_kernel32_core::codepage::{self, CodePage};
use sake_winapi::guest::{Guest, OrFault, Va};
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use super::case;
use crate::WininetCase;

/// 読む文字列の長さの上限 (終わりの 0 を含む)。
pub(super) const LIMIT: usize = 0x10000;

/// 関数の文字列の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// ANSI (バイトのまま)。
    Ansi,
    /// UTF-16 (内では UTF-8)。
    Wide,
}

/// UTF-16 の単位を UTF-8 にする。
pub(super) fn utf8(units: &[u16]) -> Vec<u8> {
    codepage::utf8::encode(units, Some(usize::MAX)).bytes
}

/// 番地 `at` の 0 で終わる文字列。NULL なら `None`。
pub(crate) fn read(guest: &mut Guest<'_>, at: Va, kind: Kind) -> Result<Option<Vec<u8>>, Halt> {
    if at.get() == 0 {
        return Ok(None);
    }
    let unreadable = || case(WininetCase::UnreadableText);
    let bytes = match kind {
        Kind::Ansi => guest.c_string(at, LIMIT).or_fault()?.map_err(|_| unreadable())?,
        Kind::Wide => guest.wide_string(at, LIMIT).or_fault()?.map_err(|_| unreadable())?.map(|units| utf8(&units)),
    };
    bytes.map(Some).ok_or_else(|| case(WininetCase::LongText))
}

/// 番地 `at` から `length` 単位の文字列 (0 も中身)。
pub(super) fn read_counted(guest: &mut Guest<'_>, at: Va, length: usize, kind: Kind) -> Result<Vec<u8>, Halt> {
    if length > LIMIT {
        return Err(case(WininetCase::LongText));
    }
    let size = match kind {
        Kind::Ansi => length,
        Kind::Wide => length.saturating_mul(2),
    };
    let mut bytes = vec![0; size];
    guest.read_into(at, &mut bytes).or_fault()?.map_err(|_| case(WininetCase::UnreadableText))?;
    Ok(match kind {
        Kind::Ansi => bytes,
        Kind::Wide => utf8(&bytes.as_chunks::<2>().0.iter().map(|&pair| u16::from_le_bytes(pair)).collect::<Vec<u16>>()),
    })
}

/// 出力先 `at` に書く。
pub(crate) fn put(guest: &mut Guest<'_>, at: Va, bytes: &[u8]) -> Result<(), Halt> {
    guest.write(at, bytes).or_fault()?.map_err(|_| case(WininetCase::UnwritableOut))
}

/// 出力先 `at` の語を読む。
pub(crate) fn word(guest: &mut Guest<'_>, at: Va) -> Result<u32, Halt> {
    let bytes = guest.read::<4>(at).or_fault()?.map_err(|_| case(WininetCase::UnreadableText))?;
    Ok(u32::from_le_bytes(bytes))
}

/// 出力先 `at` の番地の幅の番地を読む。4 GiB より上の番地は読めない番地。
pub(super) fn pointer(guest: &mut Guest<'_>, at: Va, width: Word) -> Result<u32, Halt> {
    match width {
        Word::Narrow => word(guest, at),
        Word::Wide => {
            let bytes = guest.read::<8>(at).or_fault()?.map_err(|_| case(WininetCase::UnreadableText))?;
            u32::try_from(u64::from_le_bytes(bytes)).map_err(|_| case(WininetCase::UnreadableText))
        }
    }
}

/// 内のバイトを `kind` の形の単位にする (終わりの 0 は含まない)。`page` は W の答えに使う ANSI のコードページ。
pub(super) fn shaped(value: &[u8], kind: Kind, page: CodePage) -> Result<Vec<u8>, Halt> {
    match kind {
        Kind::Ansi => Ok(value.to_vec()),
        Kind::Wide => {
            let units = codepage::wide(value, page).ok_or_else(|| case(WininetCase::NonAsciiText))?;
            Ok(units.iter().flat_map(|unit| unit.to_le_bytes()).collect())
        }
    }
}

/// 文字列の答えの出力先。
#[derive(Clone, Copy)]
pub(crate) struct Output {
    /// 入れ物。
    pub(crate) buffer: Va,
    /// 大きさの置き場。
    pub(crate) size: Va,
    /// 入れ物の大きさ (バイト)。
    pub(crate) room: u32,
}

/// 文字列の答え (終わりの 0 を含まない) を渡し、`written` を大きさにする。入れ物に終わりの 0 まで入らなければ、要るバイト数を大きさに書いて
/// 偽を返す。
pub(crate) fn deliver(guest: &mut Guest<'_>, out: Output, mut bytes: Vec<u8>, kind: Kind, written: u32) -> Result<bool, Halt> {
    let nul: usize = match kind {
        Kind::Ansi => 1,
        Kind::Wide => 2,
    };
    bytes.extend(core::iter::repeat_n(0, nul));
    let needed = sake_num::len32(bytes.len()).ok_or_else(|| case(WininetCase::LongText))?;
    if out.buffer.get() == 0 || out.room < needed {
        put(guest, out.size, &needed.to_le_bytes())?;
        return Ok(false);
    }
    put(guest, out.buffer, &bytes)?;
    put(guest, out.size, &written.to_le_bytes())?;
    Ok(true)
}

/// 4 バイトの数の答えを渡し、大きさを 4 にする。入れ物に入らなければ大きさに 4 を書いて偽を返す。
pub(super) fn deliver_word(guest: &mut Guest<'_>, out: Output, value: u32) -> Result<bool, Halt> {
    deliver_bytes(guest, out, &value.to_le_bytes())
}

/// 数のバイトを渡し、大きさをその長さにする。入れ物に入らなければ大きさにその長さを書いて偽を返す。
pub(super) fn deliver_bytes(guest: &mut Guest<'_>, out: Output, value: &[u8]) -> Result<bool, Halt> {
    let length = sake_num::len32(value.len()).ok_or_else(|| case(WininetCase::LongText))?;
    put(guest, out.size, &length.to_le_bytes())?;
    if out.buffer.get() == 0 || out.room < length {
        return Ok(false);
    }
    put(guest, out.buffer, value)?;
    Ok(true)
}
