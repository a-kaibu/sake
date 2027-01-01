//! 画面に出した一覧の描画: 背景を塗り、親に NM_CUSTOMDRAW を送る (Windows 実機 guest/listshow.golden)。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{TRUE, unsupported};
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;
use sake_gdi32::look::Op;
use sake_user32_core::listview::face::{self, Canvas};
use sake_user32_core::listview::notice::{Note, Sender};

use super::{API, Inherited, notify, state::state_of};
use crate::User;
use crate::cases::User32Case;
use crate::needs;
use crate::seq::{self, Check, Done, Effect, Param, Send, Step};
use crate::syscolor::{Color, rgb};

/// 一覧の WM_ERASEBKGND: DC `dc` のクライアントを COLOR_WINDOW で塗って TRUE。
///
/// # 契約
/// - 拒む: DC でないハンドルか、塗れなければ `End`
/// - 後: 上の通り @test(sake::guests listshow::the_default_host_matches_windows)
pub(super) fn erase(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, dc: u32) -> Result<Reply, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(sake::win::state("一覧のウィンドウが無い"))?;
    let (width, height) = window.client().size();
    let area = needs::logical_area(ctx, API, dc, [0, 0, width.cast_signed(), height.cast_signed()])?;
    needs::draw_look(ctx, Hgdi(dc), &[Op::Fill(area, rgb(Color::Window))])?;
    Ok(Reply::Return(TRUE))
}

/// 見える一覧の WM_PAINT: 消去を求められていれば自分へ WM_ERASEBKGND を送り、親に描く前の NM_CUSTOMDRAW を送る。項目の無い一覧は
/// 初めの描画で LVN_GETEMPTYTEXT も送る。どちらも親は 0 を返す。
///
/// # 契約
/// - 拒む: 項目のある一覧、[`crate::derived::paint::begin`] の拒むもの、親が 0 でない答えを返せば `End`
/// - 後: 上の順の列を始めて 0 @test(sake::guests listshow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 問うたことを覚えた後で止まる
pub(super) fn paint(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let (_, mut steps) = crate::derived::paint::begin(ctx, hwnd)?;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    if !list.rows.is_empty() {
        return Err(unsupported(API, User32Case::VisibleControlRepaint));
    }
    let prepaint = Send { hwnd: Hwnd(list.parent), message: crate::defproc::WM_NOTIFY, wparam: Param::Value(list.id), lparam: Param::ListPrepaint(hwnd), check: Check::Equals(0) };
    steps.push(Step::Send(prepaint));
    if !list.asked_empty {
        list.asked_empty = true;
        steps.push(notify(list, hwnd, Note::EmptyText, Check::Equals(0)));
    }
    steps.push(Step::Effect(Effect::Validate(hwnd)));
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// 一覧 `hwnd` が DC `dc` に項目を描く前の NMLVCUSTOMDRAW。
///
/// # 契約
/// - 拒む: 一覧の無いウィンドウは `End`
/// - 後: [`face::prepaint_bytes`] @test(sake::guests listshow::the_default_host_matches_windows)
pub(crate) fn prepaint_bytes(user: &User, hwnd: Hwnd, dc: Hgdi) -> Result<Vec<u8>, End> {
    let (Some(Inherited::List(list)), Some(window)) = (user.inherited.get(&hwnd), user.window(hwnd.0)) else {
        return Err(unsupported(API, User32Case::DerivedControlState));
    };
    let (width, height) = window.client().size();
    let sender = Sender { hwnd: hwnd.0, id: list.id, unicode: list.unicode, rows: &list.rows };
    Ok(face::prepaint_bytes(&sender, Canvas { dc: dc.0, client: sake_geom::Size { width, height }, header: list.header }))
}
