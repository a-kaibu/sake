//! 一覧を作る時の状態。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake_user32_core::listview;
use sake_user32_core::listview::act::Act;
use sake_user32_core::listview::column::{LVS_EDITLABELS, LVS_NOCOLUMNHEADER, LVS_SHAREIMAGELISTS, without_options};
use sake_user32_core::listview::images::Images;
use sake_user32_core::listview::scroll::RowHeight;
use sake_user32_core::listview::state::ListView;

use super::{API, LVS_REPORT, header, then};
use crate::api::WS_VISIBLE;
use crate::cases::User32Case;
use crate::defproc::{NF_QUERY, WM_NOTIFYFORMAT};
use crate::derived::WM_QUERYUISTATE;
use crate::inherited::{Holder, Inherited};
use crate::seq::{self, Check, Expect, Param, Send, Step};
use crate::{Encoding, User};

/// WM_CREATE: 状態を作り、親に知らせの形式を問う。
///
/// # 契約
/// - 拒む: レポート表示の他の測っていない様式なら `End`
/// - 後: 列も項目も無い状態を覚え、WM_NOTIFYFORMAT を問うて 0 @test(sake::guests listview::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 状態を覚えた後で止まる
pub(super) fn create(ctx: &mut Ctx<'_, '_, User>, holder: Holder) -> Result<Reply, End> {
    let Holder { hwnd, parent, style, visible: _ } = holder;
    let split = listview::style(style);
    if !crate::inherited::measured_style(without_options(split.rest), LVS_REPORT) {
        return Err(unsupported(API, User32Case::UnmeasuredControlStyle));
    }
    let window = ctx.dll().window(hwnd.0).ok_or(sake::win::state("作るウィンドウが無い"))?;
    let id = crate::family::menu_field(window.family, None);
    let made = match ctx.dll().inherited.get(&hwnd) {
        Some(control) => control.made(),
        None => Encoding::Ansi,
    };
    let images = Images { shared: split.rest & LVS_SHAREIMAGELISTS != 0, ..Images::default() };
    let headless = split.rest & LVS_NOCOLUMNHEADER != 0;
    let list = ListView { headless, images, made, single: split.single, id, parent: parent.0, edit_labels: split.rest & LVS_EDITLABELS != 0, top: Some(0), line: RowHeight::DEFAULT.0, ..ListView::default() };
    ctx.dll_mut().inherited.insert(hwnd, Inherited::List(Box::new(list)));
    header::create(ctx, hwnd)?;
    if style & WS_VISIBLE != 0 {
        header::lay_out(ctx, hwnd)?;
    }
    let ask = Step::Send(Send { hwnd: parent, message: WM_NOTIFYFORMAT, wparam: Param::Value(hwnd.0), lparam: Param::Value(NF_QUERY), check: Check::Answer });
    let state = Step::Send(Send { hwnd: parent, message: WM_QUERYUISTATE, wparam: Param::Value(0), lparam: Param::Value(0), check: Check::Expect(Expect::Equals(0)) });
    seq::answering(ctx, vec![ask, then(hwnd, Act::Format), state, Step::Succeed], 0)
}
