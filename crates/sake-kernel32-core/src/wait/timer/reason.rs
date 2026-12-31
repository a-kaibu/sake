//! 待機可能タイマの理由 (REASON_CONTEXT) の確かめ (kernel32 の `SetWaitableTimerEx`)。

#[cfg(test)]
mod tests;

use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::{Head, Reasoned};

/// 理由の文字列の単位の数の上限 (UNICODE_STRING の長さは 16 ビットのバイト数)。
const LONGEST: usize = 0x7FFF;

/// 番地 `at` の理由の文字列が空か。
fn blank(guest: &mut Guest<'_>, at: u32) -> Result<bool, Halt> {
    Ok(guest.wide_string(Va::new(at), LONGEST)?.is_some_and(|text| text.is_empty()))
}

/// 番地 `reason` の理由を確かめ、拒むならそのエラー。理由は省電力の記録に出るだけで、タイマの動きは理由の無い復帰の指定と同じ。
/// 旗、版、示し方ごとの中身の順に読む (guest/timerapc.golden の reason の行)。
///
/// # 契約
/// - 後: 知らない版と示し方、空の文字列、NULL の文字列は ERROR_INVALID_PARAMETER、奇数の番地の文字列は ERROR_DATATYPE_MISALIGNMENT、他は `None` @test(a_reason_is_refused_by_its_shape) @test(sake::guests timerapc::the_default_host_matches_windows)
///
/// # Errors
/// 理由か文字列に触れられなければ [`Halt::Fault`]。
pub fn refusal(guest: &mut Guest<'_>, reason: Va) -> Result<Option<WinError>, Halt> {
    let [flags] = guest.words::<1>(reason.wrapping_add(4))?;
    let [version, _, first] = guest.words::<3>(reason)?;
    Ok(match Reasoned::of(Head { version, flags }) {
        None => Some(WinError::INVALID_PARAMETER),
        Some(Reasoned::Unspecified) => None,
        Some(Reasoned::Simple) if first == 0 => Some(WinError::INVALID_PARAMETER),
        Some(Reasoned::Simple) if first & 1 != 0 => Some(WinError::MISALIGNED_REASON),
        Some(Reasoned::Simple) => blank(guest, first)?.then_some(WinError::INVALID_PARAMETER),
        Some(Reasoned::Detailed) => {
            let [.., count, strings] = guest.words::<6>(reason)?;
            let mut entry = Va::new(strings);
            for _ in 0..count {
                let [string] = guest.words::<1>(entry)?;
                blank(guest, string)?;
                entry = entry.wrapping_add(4);
            }
            None
        }
    })
}
