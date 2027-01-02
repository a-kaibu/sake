//! `SetMetaFileBitsEx`: ゲストのバイト列から WMF を作る (guest/playstate.golden)。

use sake_num::host_len;
use sake_winapi::args::DataLength;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::making::Files;
use super::{Format, Metafile};
use crate::cases::Gdi32Case;

#[cfg(test)]
pub(crate) mod tests;

/// 見出しの大きさ (バイト)。
const HEADER: usize = 18;
/// 受ける長さの上限 (16 MiB)。
const LARGEST: u32 = 0x100_0000;

/// メタファイルを足す関数の借りる状態。
pub struct Holding<'a> {
    /// メタファイルの表。
    pub files: &'a mut dyn Files,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// バイト列の読み方の結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    /// 見出しが WMF でない (`ERROR_INVALID_DATA`)。
    Invalid,
    /// 終わりのレコードが無い (最後のエラーを変えない)。
    Cut,
    /// レコードの長さが壊れたバイト列。切らずに全部を持つ (同じ golden の record.*)。見出しの大きさはこの長さ。
    Broken(Vec<u8>),
    /// 測っていない長さ。
    Unmeasured,
    /// 終わりのレコードまでの WMF。見出しの大きさは、この長さにする。
    Whole(Vec<u8>),
}

/// `bytes` を WMF として読む。
///
/// # 契約
/// - 後: `Whole` と `Broken` の長さは 2 の倍数で、`bytes` より長くなく、見出しの大きさの欄はその半分 @test(crate::metafile::bits::tests::a_whole_file_says_its_size)
#[must_use]
pub fn shape(bytes: &[u8]) -> Shape {
    let Some((&[kind, 0, 9, 0, 0, version, ..], _)) = bytes.split_first_chunk::<HEADER>() else { return Shape::Invalid };
    if !matches!(kind, 1 | 2) || !matches!(version, 1 | 3) {
        return Shape::Invalid;
    }
    let mut end = HEADER;
    loop {
        let Some(&[a, b, c, d, function0, function1]) = bytes.get(end..).and_then(|rest| rest.first_chunk::<6>()) else { return Shape::Cut };
        let next = usize::try_from(u32::from_le_bytes([a, b, c, d])).ok().filter(|&words| words >= 3).and_then(|words| words.checked_mul(2)).and_then(|length| end.checked_add(length));
        let Some(next) = next.filter(|&next| next <= bytes.len()) else { return match sized(bytes, bytes.len()) {
            Some(held) => Shape::Broken(held),
            None => Shape::Unmeasured,
        } };
        end = next;
        if [function0, function1] == [0, 0] {
            return match sized(bytes, end) {
                Some(held) => Shape::Whole(held),
                None => Shape::Unmeasured,
            };
        }
    }
}

/// `bytes` の先頭 `length` バイトで、見出しの大きさをその半分にしたもの。長さが奇数なら測っていないので `None`。
fn sized(bytes: &[u8], length: usize) -> Option<Vec<u8>> {
    let mut held = bytes.get(..length)?.to_vec();
    let half = u32::try_from(length >> 1).ok().filter(|_| length.is_multiple_of(2))?;
    held.get_mut(6..10)?.copy_from_slice(&half.to_le_bytes());
    // 種類 2 (ディスク) は 1 (メモリ) にする (guest/playstate.golden の type.2)。
    held.get_mut(0..2)?.copy_from_slice(&1_u16.to_le_bytes());
    Some(held)
}

/// `SetMetaFileBitsEx`。
///
/// # Errors
///
/// 受けるには長すぎる長さと、奇数の長さの壊れたバイト列 (どちらも測っていない)。読めないバイト列は呼び手のアクセス違反。
pub fn set_meta_file_bits_ex(mut lent: Holding<'_>, (size, data): (DataLength, Va)) -> Result<Answer, Halt> {
    if host_len(size.0) < HEADER {
        return Ok(Answer::fail(WinError::INVALID_DATA, 0));
    }
    if size.0 > LARGEST {
        return Err(Halt::Refused(Gdi32Case::MetafileBits.into()));
    }
    let bytes = lent.guest.read_vec(data, host_len(size.0))?;
    match shape(&bytes) {
        Shape::Invalid => Ok(Answer::fail(WinError::INVALID_DATA, 0)),
        Shape::Cut => Ok(Answer::new(0)),
        Shape::Unmeasured => Err(Halt::Refused(Gdi32Case::MetafileBits.into())),
        Shape::Whole(bytes) | Shape::Broken(bytes) => {
            let held = lent.files.add_metafile(Metafile { format: Format::Windows, bytes }).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
            Ok(Answer::new(held.0))
        }
    }
}
