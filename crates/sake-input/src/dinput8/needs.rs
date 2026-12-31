//! dinput8 が他の DLL とプロセス全体に頼むこと。dinput8 の処理の関数が自分の状態 ([`super::Dinput8`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake::win::ctx::Ctx;
use sake::win::args::Hwnd;
use sake_user32::{Family, Moves, Travel, User};
use sake_user32::input::feeds::Watch;
use sake_num::{Absent, OrAbsent};

use super::Dinput8;
use sake_dinput_core::device::Front;
use sake_dinput_core::object::{Edition, Gear};

/// 今の前面のウィンドウと、`window` が活性でなくなった回数 (user32 の活性とウィンドウ)。
///
/// # 契約
/// - 後: 前面のウィンドウと、`window` に WM_ACTIVATE (WA_INACTIVE) が届いた回数 (`window` が無ければ `None`) @test(sake::guests dinputfg::the_default_host_matches_windows)
pub(super) fn front(ctx: &Ctx<'_, '_, Dinput8>, window: Option<Hwnd>) -> Front {
    front_of(&ctx.under().user, window)
}

/// [`front`] の user32 の状態からの答え。
pub(super) fn front_of(user: &User, window: Option<Hwnd>) -> Front {
    let losses = window.and_then(|hwnd| user.deactivations(hwnd));
    Front { hwnd: user.desktop.activation.foreground(), losses }
}

/// 今までに届いた、装置 `gear` のキーの出来事の数 (user32 の走査コードの表)。マウスの状態は取得の前の出来事も含むので 0。
pub(super) const fn events_of(user: &User, gear: Gear) -> u64 {
    let desktop = &user.desktop;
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
pub(super) fn left_of(user: &User, edition: Edition, window: Option<Hwnd>, feed: u32) -> Option<Travel> {
    window.and_then(|hwnd| user.left(hwnd)).map(|left| plus_placed(user, seen(edition, left), feed))
}

/// 今までのマウスの動きの合計と、行き先 `feed` が数えた SendInput の絶対の位置の差。
pub(super) fn travel(ctx: &Ctx<'_, '_, Dinput8>, edition: Edition, feed: u32) -> Travel {
    travel_of(&ctx.under().user, edition, feed)
}

/// [`travel`] の user32 の状態からの答え。
pub(super) fn travel_of(user: &User, edition: Edition, feed: u32) -> Travel {
    plus_placed(user, seen(edition, user.desktop.pointer.moves()), feed)
}

/// `travel` に行き先 `feed` が数えた絶対の位置の差を足したもの。
fn plus_placed(user: &User, travel: Travel, feed: u32) -> Travel {
    let [x, y] = user.desktop.feeds.get(feed).map(|watch| watch.feed.placed()).absent_default(Absent::NotFound);
    travel.and(Travel { x, y, wheel: 0 })
}

/// 行き先 `feed`。
pub(super) fn feed<'a>(ctx: &'a mut Ctx<'_, '_, Dinput8>, feed: u32) -> Option<&'a mut Watch> {
    ctx.under_mut().user.desktop.feeds.get_mut(feed)
}

/// 行き先 `feed` を捨てる。
pub(super) fn close(ctx: &mut Ctx<'_, '_, Dinput8>, feed: u32) {
    ctx.under_mut().user.desktop.feeds.close(feed);
}

/// 協調レベルを結び付けられるウィンドウか: 親の無いウィンドウ (持ち主はあってよい)。ウィンドウが無ければ `None`。
///
/// # 契約
/// - 後: 子ウィンドウなら偽、他は真 @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputwheel::the_default_host_matches_windows)
pub(super) fn attachable_of(user: &User, hwnd: Hwnd) -> Option<bool> {
    match user.window(hwnd.0).map(|window| &window.family) {
        Some(Family::Top | Family::Owned { .. }) => Some(true),
        Some(Family::Child { .. }) => Some(false),
        None => None,
    }
}
