//! dinput8 が他の DLL とプロセス全体に頼むこと。dinput8 の処理の関数が自分の状態 ([`super::Dinput8`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake::end::End;
use sake::win::api::unsupported;
use crate::dinput8::cases::Dinput8Case;
use sake::win::ctx::Ctx;
use sake::win::args::Hwnd;
use sake_user32::{Family, Moves, Travel};
use sake_user32::input::feeds::Watch;
use sake_num::{Absent, OrAbsent};

use super::Dinput8;
use super::device::Front;
use super::object::{Edition, Gear};

/// 今の前面のウィンドウと、`window` が活性でなくなった回数 (user32 の活性とウィンドウ)。
///
/// # 契約
/// - 後: 前面のウィンドウと、`window` に WM_ACTIVATE (WA_INACTIVE) が届いた回数 (`window` が無ければ `None`) @test(sake::guests dinputfg::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
pub(super) fn front(ctx: &Ctx<'_, '_, Dinput8>, window: Option<Hwnd>) -> Front {
    let user = &ctx.under().user;
    let losses = window.and_then(|hwnd| user.window(hwnd.0)).map(|window| window.deactivations);
    Front { hwnd: user.desktop.activation.foreground(), losses }
}

/// 今までに届いた、装置 `gear` のキーの出来事の数 (user32 の走査コードの表)。マウスの状態は取得の前の出来事も含むので 0。
pub(super) const fn events(ctx: &Ctx<'_, '_, Dinput8>, gear: Gear) -> u64 {
    let desktop = &ctx.under().user.desktop;
    match gear {
        Gear::Keyboard => desktop.scans.events(),
        Gear::Mouse(_) => 0,
    }
}

/// 世代 `edition` の装置に届くマウスの動き。DirectInput 8 には SendInput の絶対の位置の移動が届かない。
const fn seen(edition: Edition, moves: Moves) -> Travel {
    match edition {
        Edition::Classic => moves.all,
        Edition::Eight => moves.device,
    }
}

/// `window` が最後に活性でなくなったときのマウスの動きの合計 (ウィンドウが無ければ `None`)。
pub(super) fn left(ctx: &Ctx<'_, '_, Dinput8>, edition: Edition, window: Option<Hwnd>, feed: u32) -> Option<Travel> {
    window.and_then(|hwnd| ctx.under().user.window(hwnd.0)).map(|window| plus_placed(ctx, seen(edition, window.left), feed))
}

/// 今までのマウスの動きの合計と、行き先 `feed` が数えた SendInput の絶対の位置の差。
pub(super) fn travel(ctx: &Ctx<'_, '_, Dinput8>, edition: Edition, feed: u32) -> Travel {
    plus_placed(ctx, seen(edition, ctx.under().user.desktop.pointer.moves()), feed)
}

/// `travel` に行き先 `feed` が数えた絶対の位置の差を足したもの。
fn plus_placed(ctx: &Ctx<'_, '_, Dinput8>, travel: Travel, feed: u32) -> Travel {
    let [x, y] = ctx.under().user.desktop.feeds.get(feed).map(|watch| watch.feed.placed()).absent_default(Absent::NotFound);
    travel.and(Travel { x, y, wheel: 0 })
}

/// 行き先 `feed`。
pub(super) fn feed<'a>(ctx: &'a mut Ctx<'_, '_, Dinput8>, feed: u32) -> Option<&'a mut Watch> {
    ctx.under_mut().user.desktop.feeds.get_mut(feed)
}

/// 行き先 `watch` を加えて番号を返す。
pub(super) fn open(ctx: &mut Ctx<'_, '_, Dinput8>, watch: Watch) -> u32 {
    ctx.under_mut().user.desktop.feeds.open(watch)
}

/// 行き先 `feed` を捨てる。
pub(super) fn close(ctx: &mut Ctx<'_, '_, Dinput8>, feed: u32) {
    ctx.under_mut().user.desktop.feeds.close(feed);
}

/// 左・右・中のボタンの状態。
///
/// # 契約
/// - 後: 押しているボタンのバイトが 0x80、他は 0 @test(sake::guests dinput5::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: どのボタンの組でも (読むだけ)
pub(super) fn buttons(ctx: &Ctx<'_, '_, Dinput8>) -> [u8; 3] {
    ctx.under().user.desktop.pointer.buttons()
}

/// `since` 個目の後のキーの出来事だけを見た、番号 (DIK_*) ごとのキーの状態。
///
/// # 契約
/// - 後: 押しているキーの番号のバイトが 0x80、他は 0 @test(sake::guests dinputfg::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
pub(super) fn keys_since(ctx: &Ctx<'_, '_, Dinput8>, since: u64) -> [u8; 256] {
    ctx.under().user.desktop.scans.since(since)
}

/// 協調レベルを結び付けられるウィンドウか: 親の無いウィンドウ (持ち主はあってよい)。
///
/// # 契約
/// - 拒む: 無いウィンドウなら `End`
/// - 後: 子ウィンドウなら偽、他は真 @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputwheel::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
pub(super) fn attachable(ctx: &Ctx<'_, '_, Dinput8>, api: &'static str, hwnd: Hwnd) -> Result<bool, End> {
    match ctx.under().user.window(hwnd.0).map(|window| &window.family) {
        Some(Family::Top | Family::Owned { .. }) => Ok(true),
        Some(Family::Child { .. }) => Ok(false),
        None => Err(unsupported(api, Dinput8Case::MissingWindow)),
    }
}
