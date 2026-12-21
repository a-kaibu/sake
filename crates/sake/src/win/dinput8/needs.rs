//! dinput8 が他の DLL とプロセス全体に頼むこと。dinput8 の処理の関数が自分の状態 ([`super::Dinput8`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::Dinput8Case;
use crate::win::ctx::Ctx;
use crate::win::user32::{Family, Hwnd, Travel};

use super::Dinput8;
use super::device::Front;
use super::object::Gear;

/// 今の前面のウィンドウと、`window` が活性でなくなった回数 (user32 の活性とウィンドウ)。
///
/// # 契約
/// - 後: 前面のウィンドウと、`window` に WM_ACTIVATE (WA_INACTIVE) が届いた回数 (`window` が無ければ `None`) @test(sake::guests dinputfg::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Dinput8>, Option<Hwnd>) -> Front)]
pub(super) fn front(ctx: &Ctx<'_, '_, Dinput8>, window: Option<Hwnd>) -> Front {
    let user = &ctx.view().user32;
    let losses = window.and_then(|hwnd| user.window(hwnd.0)).map(|window| window.deactivations);
    Front { hwnd: user.desktop.activation.foreground(), losses }
}

/// 今までに届いた、装置 `gear` のキーかボタンの出来事の数 (user32 の走査コードの表とマウスの表)。
///
/// # 契約
/// - 後: 装置の種類の、届いた出来事の数
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 数はどの値でも (読むだけ)
#[flux_rs::spec(fn(&Ctx<Dinput8>, Gear) -> u64)]
pub(super) const fn events(ctx: &Ctx<'_, '_, Dinput8>, gear: Gear) -> u64 {
    let desktop = &ctx.view().user32.desktop;
    match gear {
        Gear::Keyboard => desktop.scans.events(),
        Gear::Mouse(_) => desktop.pointer.events(),
    }
}

/// 今までのマウスの動きの合計。
///
/// # 契約
/// - 後: 動きの合計
/// - 失敗: 何も変えない
pub(super) const fn travel(ctx: &Ctx<'_, '_, Dinput8>) -> Travel {
    ctx.view().user32.desktop.pointer.travel()
}

/// `since` 個目の後のボタンの出来事だけを見た、左・右・中のボタンの状態。
///
/// # 契約
/// - 後: 押しているボタンのバイトが 0x80、他は 0 @test(sake::guests dinput5::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Ctx<Dinput8>, u64) -> [u8; 3])]
pub(super) fn buttons_since(ctx: &Ctx<'_, '_, Dinput8>, since: u64) -> [u8; 3] {
    ctx.view().user32.desktop.pointer.since(since)
}

/// `since` 個目の後のキーの出来事だけを見た、番号 (DIK_*) ごとのキーの状態。
///
/// # 契約
/// - 後: 押しているキーの番号のバイトが 0x80、他は 0 @test(sake::guests dinputfg::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Ctx<Dinput8>, u64) -> [u8; 256])]
pub(super) fn keys_since(ctx: &Ctx<'_, '_, Dinput8>, since: u64) -> [u8; 256] {
    ctx.view().user32.desktop.scans.since(since)
}

/// 協調レベルを結び付けられるウィンドウか: 生きていて親の無いウィンドウ。
///
/// # 契約
/// - 拒む: 無いウィンドウと、親のあるウィンドウなら `End`
/// - 後: 結び付けられる @test(sake::guests dinput8::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Dinput8>, &str, Hwnd) -> Result<(), End>)]
pub(super) fn top_window(ctx: &Ctx<'_, '_, Dinput8>, api: &'static str, hwnd: Hwnd) -> Result<(), End> {
    match ctx.view().user32.window(hwnd.0).map(|window| &window.family) {
        Some(Family::Top) => Ok(()),
        Some(Family::Child { .. }) => Err(unsupported(api, Dinput8Case::WindowNotTop)),
        None => Err(unsupported(api, Dinput8Case::MissingWindow)),
    }
}
