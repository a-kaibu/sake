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

/// 今までに届いた、装置 `gear` のキーの出来事の数 (user32 の走査コードの表)。マウスの状態は取得の前の出来事も含むので 0。
///
/// # 契約
/// - 後: キーボードなら届いたキーの出来事の数、マウスなら 0
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 数はどの値でも (読むだけ)
#[flux_rs::spec(fn(&Ctx<Dinput8>, Gear) -> u64)]
pub(super) const fn events(ctx: &Ctx<'_, '_, Dinput8>, gear: Gear) -> u64 {
    let desktop = &ctx.view().user32.desktop;
    match gear {
        Gear::Keyboard => desktop.scans.events(),
        Gear::Mouse(_) => 0,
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

/// 左・右・中のボタンの状態。
///
/// # 契約
/// - 後: 押しているボタンのバイトが 0x80、他は 0 @test(sake::guests dinput5::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: どのボタンの組でも (読むだけ)
#[flux_rs::spec(fn(&Ctx<Dinput8>) -> [u8; 3])]
pub(super) fn buttons(ctx: &Ctx<'_, '_, Dinput8>) -> [u8; 3] {
    ctx.view().user32.desktop.pointer.buttons()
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

/// 協調レベルを結び付けられるウィンドウか: 親の無いウィンドウ (持ち主はあってよい)。
///
/// # 契約
/// - 拒む: 無いウィンドウなら `End`
/// - 後: 子ウィンドウなら偽、他は真 @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputwheel::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Dinput8>, &str, Hwnd) -> Result<bool, End>)]
pub(super) fn attachable(ctx: &Ctx<'_, '_, Dinput8>, api: &'static str, hwnd: Hwnd) -> Result<bool, End> {
    match ctx.view().user32.window(hwnd.0).map(|window| &window.family) {
        Some(Family::Top | Family::Owned { .. }) => Ok(true),
        Some(Family::Child { .. }) => Ok(false),
        None => Err(unsupported(api, Dinput8Case::MissingWindow)),
    }
}
