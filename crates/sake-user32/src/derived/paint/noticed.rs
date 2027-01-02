//! ボタンの NM_CUSTOMDRAW の中身と、点線と下線を隠す状態。

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::state;

use sake_gdi32::Hgdi;

use super::super::super::{Family, Hwnd};
use super::NM_CUSTOMDRAW;
use crate::User;
use crate::cases::User32Case;

/// CDIS_FOCUS。
const FOCUSED: u32 = 0x10;
/// CDIS_SHOWKEYBOARDCUES。
const CUES: u32 = 0x200;

/// NM_CUSTOMDRAW の NMCUSTOMDRAW の 48 バイト (項目の番号とその引数は 0)。
///
/// # 契約
/// - 拒む: 無いボタンは内部の不変条件の違反
/// - 後: 通知の頭・段 `stage`・DC・クライアントの全体・状態 ([`item_state`]) @test(sake::guests japan::wizpaint::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&User, Hwnd, Hgdi, u32) -> Result<Vec<u8>, End>)]
pub(crate) fn custom_draw(user: &User, hwnd: Hwnd, dc: Hgdi, stage: u32) -> Result<Vec<u8>, End> {
    let window = user.window(hwnd.0).ok_or(state("描くボタンが無い"))?;
    let Family::Child { id, .. } = window.family else { return Err(state("子でないボタン")) };
    let sake_geom::Size { width, height } = window.client().size();
    let focused = user.queues.get(&window.thread).is_some_and(|queue| queue.focus.hwnd() == Some(hwnd));
    Ok(sake::guest::le_bytes(&[hwnd.0, id, NM_CUSTOMDRAW, stage, dc.0, 0, 0, width, height, 0, item_state(focused, hidden(user, hwnd, "DefWindowProcA")?), 0]))
}

/// ボタン `hwnd` が点線と下線を隠しているか。
///
/// # 契約
/// - 拒む: 片方だけを隠す状態のボタンの描き方は測っていないので `End`
/// - 後: 両方を隠していれば真 @test(sake::guests japan::wizcues::the_japanese_host_matches_windows)
pub(super) fn hidden(user: &User, hwnd: Hwnd, api: &'static str) -> Result<bool, End> {
    let cues = user.marks.cues(hwnd);
    if cues.focus != cues.accel {
        return Err(unsupported(api, User32Case::UnmeasuredUiState));
    }
    Ok(cues.focus)
}

/// NM_CUSTOMDRAW の項目の状態。
///
/// # 契約
/// - 後: フォーカスがあれば CDIS_FOCUS、点線と下線を隠していなければ CDIS_SHOWKEYBOARDCUES @kani(user_themed_button_state)
#[must_use]
#[flux_rs::spec(fn(bool, bool) -> u32)]
pub(super) const fn item_state(focused: bool, hidden: bool) -> u32 {
    let cues = if hidden { 0 } else { CUES };
    if focused { cues | FOCUSED } else { cues }
}
