//! 一覧のスクロールバーの範囲を置く。範囲の決まりは [`sake_user32_core::listview::bars`]。

use sake::end::End;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_geom::Size;
use sake_num::{Absent, OrAbsent};
use sake_user32_core::listview::act::Act;
use sake_user32_core::listview::bars::{self, Content};
use sake_user32_core::scroll::Side;

use super::state::state_of;
use crate::User;
use crate::seq::{Effect, Step};

/// 画面に出す一覧 `list` の向き `side` の範囲を、今の中身に合わせる段。WS_VISIBLE でない一覧は置かない。
///
/// # 契約
/// - 拒む: 一覧のウィンドウが無いか、[`crate::scroll::list_range`] の拒むもの
/// - 後: 範囲を置き、バーが出入りすれば枠を変える段 @test(sake::guests listscroll::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 範囲を覚えた後で止まる
pub(super) fn place(ctx: &mut Ctx<'_, '_, User>, list: Hwnd, side: Side) -> Result<Vec<Step>, End> {
    let window = ctx.dll().window(list.0).ok_or(sake::win::state("一覧のウィンドウが無い"))?;
    if window.style & crate::api::WS_VISIBLE == 0 {
        return Ok(Vec::new());
    }
    let (client, style) = (window.client().size(), window.style);
    let full = sake_user32_core::child::unbarred(Size { width: client.0, height: client.1 }, style);
    let state = state_of(ctx.dll_mut(), list)?;
    let content = Content {
        rows: u32::try_from(state.rows.len()).map_err(|_| sake::win::state("項目の数が 32 ビットを超えた"))?,
        row: state.line,
        head: state.header,
        columns: state.columns.iter().fold(0_u32, |sum, column| sum.saturating_add(column.width)),
        top: state.top.absent(Absent::Unset, 0),
    };
    let ranges = bars::ranges(content, full);
    let range = match side {
        Side::Vertical => ranges.vertical,
        Side::Horizontal => ranges.horizontal,
    };
    let head = Hwnd(state.head);
    let (headed, band) = (state.header != 0, state.header);
    let mut steps = crate::scroll::list_range(ctx, list, side, range)?;
    // バーが出入りしてクライアントが変われば、見出しを置き直す。
    if !steps.is_empty() {
        steps.push(Step::Effect(Effect::ListBars { hwnd: list, band }));
        if headed {
            steps.extend(super::header::placing::relaying(ctx, list, head)?);
        }
    }
    Ok(steps)
}

/// 縦と横の範囲を順に置く段。
///
/// # 契約
/// - 後: [`place`] を縦と横で行う段 @test(sake::guests listscroll::the_default_host_matches_windows)
pub(super) const fn placing_steps(list: Hwnd) -> [Step; 2] {
    [super::then(list, Act::Bars(Side::Vertical)), super::then(list, Act::Bars(Side::Horizontal))]
}
