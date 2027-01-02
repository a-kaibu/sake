//! `GetClipboardFormatNameW` (Windows 実機 guest/appask.golden)。

#[cfg(test)]
mod tests;

use sake_core::end::{Broken, Case};
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{NameView, registered};
use crate::cases::User32Case;

/// ASCII の名前 `name` を `room` 字の入れ物へ収めた UTF-16 のバイト列。収まらない字は切り、0 で終える。
///
/// # 契約
/// - 拒む: 一字も入らない大きさ (2 より小さい) なら `None`
/// - 後: 名前の先頭から `room - 1` 字までと 0 @test(a_wide_name_is_cut_to_the_buffer)
#[must_use]
pub fn fitted_wide_name(name: &[u8], room: u32) -> Option<Vec<u8>> {
    if room < 2 {
        return None;
    }
    let kept = name.iter().zip(1..room).map(|(unit, _)| unit);
    Some(kept.chain(&[0]).flat_map(|&unit| u16::from(unit).to_le_bytes()).collect())
}

/// `GetClipboardFormatNameW`。名前は RegisterClipboardFormat の受けた ASCII のもの。
///
/// # Errors
///
/// 書けなければ access violation。
///
/// # 契約
/// - 後: 登録した形式でない番号は ERROR_INVALID_PARAMETER、登録していない番号は ERROR_INVALID_HANDLE、負の大きさは ERROR_NOACCESS、0 と 1 は ERROR_INSUFFICIENT_BUFFER で 0 (何も書かない)。他は収まるだけの字を 0 を付けて書き、書いた字の数を返す (最後のエラーは変えない) @test(a_wide_name_is_answered_by_format) @test(sake::guests appask::the_default_host_matches_windows)
pub fn format_name_w(mut view: NameView<'_>, (format, buffer, size): (Number, Va, Number)) -> Result<Answer, Halt> {
    let name = match registered(view.atoms, format.0) {
        Ok(name) => name,
        Err(answer) => return Ok(answer),
    };
    if size.0.cast_signed() < 0 {
        return Ok(Answer::fail(WinError::NEGATIVE_NAME_ROOM, 0));
    }
    if name.iter().any(|unit| !unit.is_ascii()) {
        return Err(Halt::Refused(Case::from(User32Case::NameOver255BytesOrNonAscii)));
    }
    let Some(bytes) = fitted_wide_name(name, size.0) else { return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0)) };
    let written = sake_num::len32((bytes.len() / 2).saturating_sub(1)).ok_or(Halt::Broken(Broken::State("形式の名前の長さが 32 ビットを超えた")))?;
    view.guest.write(buffer, &bytes)?;
    Ok(Answer::new(written))
}
