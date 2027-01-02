//! 一覧のスクロールバーの範囲を置く。範囲の決まりは [`sake_user32_core::listview::bars`]。

use sake::end::End;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_geom::Size;
use sake_user32_core::listview::act::Act;
use sake_user32_core::listview::bars::{self, Occasion};

use super::state::state_of;
use crate::User;
use crate::scroll::Client;
use crate::seq::{Effect, Step};

/// 画面に出す一覧 `list` の向き `side` の範囲を、今の中身に合わせる段。WS_VISIBLE でない一覧は置かない。
///
/// # 契約
/// - 拒む: 一覧のウィンドウが無いか、[`crate::scroll::list_ranges`] の拒むもの
/// - 後: 範囲を置き、バーが出入りすれば枠を変える段と見出しの置き直しの段 @test(sake::guests listscroll::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 範囲を覚えた後で止まる
pub(super) fn place(ctx: &mut Ctx<'_, '_, User>, list: Hwnd, occasion: Occasion) -> Result<Vec<Step>, End> {
    let window = ctx.dll().window(list.0).ok_or(sake::win::state("一覧のウィンドウが無い"))?;
    if window.style & crate::api::WS_VISIBLE == 0 {
        return Ok(Vec::new());
    }
    let (client, style) = (window.client().size(), window.style);
    let full = sake_user32_core::child::unbarred(Size { width: client.0, height: client.1 }, style);
    let state = state_of(ctx.dll_mut(), list)?;
    let ranges = bars::list_ranges(state, full).ok_or(sake::win::state("項目の数が 32 ビットを超えた"))?;
    let head = Hwnd(state.head);
    let headed = state.header != 0;
    let (client, mut steps) = crate::scroll::list_ranges(ctx, list, ranges, occasion)?;
    // バーが出入りしてクライアントが変われば、見出しを置き直す。置き直しは、枠が変わった後のクライアントの大きさで問う。
    if client != Client::Kept && headed {
        steps.push(super::then(list, Act::Relay(head.0)));
    }
    // 広がった見出しは全体を描き直す。
    if client == Client::Widened && headed {
        steps.push(Step::Effect(Effect::ListBars { hwnd: head, whole: true }));
    }
    Ok(steps)
}

/// 全ての項目を消して、バーを置き直す段。
///
/// # 契約
/// - 後: 消去の段と [`placing_step`] @test(sake::guests listscroll::the_default_host_matches_windows)
pub(super) fn clearing_steps(list: Hwnd) -> Vec<Step> {
    vec![super::then(list, Act::DeleteAll), placing_step(list)]
}

/// バーを置く段。
///
/// # 契約
/// - 後: [`place`] を行う段 @test(sake::guests listscroll::the_default_host_matches_windows)
pub(super) const fn placing_step(list: Hwnd) -> Step {
    super::then(list, Act::Bars(Occasion::Changed))
}
