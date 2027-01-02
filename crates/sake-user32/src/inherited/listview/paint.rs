//! 画面に出した一覧の描画: 背景を塗り、親に NM_CUSTOMDRAW を送る (Windows 実機 guest/listshow.golden)。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{TRUE, unsupported};
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;
use sake_gdi32::look::Op;
use sake_user32_core::listview::face::{self, Canvas};
use sake_user32_core::listview::repaint::Redraw;
use sake::guest::le_bytes;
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

/// `hwnd` が見せてから WM_NCPAINT を受けていなければ、それを送る段。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: 上の通り @test(sake::guests listgrow::the_default_host_matches_windows)
pub(super) fn framing(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    let unpainted = ctx.dll_mut().paints.get_mut(hwnd).ok_or(sake::win::state("描くウィンドウが無い"))?.border.painted();
    let send = Send { hwnd, message: crate::input::api::WM_NCPAINT, wparam: Param::Value(1), lparam: Param::Value(0), check: Check::Nothing };
    Ok(if unpainted { vec![Step::Send(send)] } else { Vec::new() })
}

/// 見える一覧の WM_PAINT: 消去を求められていれば自分へ WM_ERASEBKGND を送り、親に描く前の NM_CUSTOMDRAW を送る。項目の無い一覧は
/// 初めの描画で LVN_GETEMPTYTEXT も送る。どちらも親は 0 を返す。
/// 項目のある一覧はその後に、更新の領域に掛かる行の枡を描く。
///
/// # 契約
/// - 拒む: [`super::cells::steps`] の拒むもの、親が 0 でない答えを返せば `End`
/// - 後: 上の順の列を始めて 0 @test(sake::guests listshow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 問うたことを覚えた後で止まる
pub(super) fn paint(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    // 描き直しを止めている間の WM_PAINT は測っていない。
    if state_of(ctx.dll_mut(), hwnd)?.redraw != Redraw::On {
        return Err(unsupported(API, User32Case::VisibleControlRepaint));
    }
    let update = ctx.dll().paints.get(hwnd).ok_or(sake::win::state("描く一覧が無い"))?;
    let painted = crate::seq::outgoing::erasing(hwnd, update.erase);
    let cells = super::cells::steps(ctx, hwnd)?;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    // 見出しは一覧より先に描く (guest/listgrow.golden の WM_PAINT の中の見出し)。
    let mut steps = vec![Step::Paint(Hwnd(list.head))];
    steps.extend(framing(ctx, hwnd)?);
    steps.extend(painted);
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let prepaint = Send { hwnd: Hwnd(list.parent), message: crate::defproc::WM_NOTIFY, wparam: Param::Value(list.id), lparam: Param::ListPrepaint(hwnd), check: Check::Equals(0) };
    steps.push(Step::Send(prepaint));
    if list.rows.is_empty() && !list.asked_empty {
        list.asked_empty = true;
        steps.push(notify(list, hwnd, Note::EmptyText, Check::Equals(0)));
    }
    steps.extend(cells);
    steps.push(Step::Effect(Effect::Validate(hwnd)));
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// 一覧 `hwnd` が DC `dc` に項目を描く前の NMLVCUSTOMDRAW か、一覧の見出し `hwnd` が描く前の NMCUSTOMDRAW。
///
/// # 契約
/// - 拒む: 一覧でも見出しでもないウィンドウは `End`
/// - 後: [`face::prepaint_bytes`] か [`face::header_prepaint`] @test(sake::guests listshow::the_default_host_matches_windows) @test(sake::guests listgrow::the_default_host_matches_windows)
pub(crate) fn prepaint_bytes(user: &User, hwnd: Hwnd, dc: Hgdi) -> Result<Vec<u8>, End> {
    let window = user.window(hwnd.0).ok_or(unsupported(API, User32Case::DerivedControlState))?;
    let (width, height) = window.client().size();
    let Some(Inherited::List(list)) = user.inherited.get(&hwnd) else {
        let heads = |list| matches!(user.inherited.get(&list), Some(Inherited::List(state)) if state.head == hwnd.0);
        if !user.parent_of(hwnd).is_some_and(heads) {
            return Err(unsupported(API, User32Case::DerivedControlState));
        }
        let at = face::HeaderCanvas { header: hwnd.0, dc: dc.0, client: sake_geom::Size { width, height } };
        return Ok(le_bytes(&face::header_prepaint(at)));
    };
    let sender = Sender { hwnd: hwnd.0, id: list.id, unicode: list.unicode, rows: &list.rows };
    let paint = user.paints.get(hwnd).ok_or(unsupported(API, User32Case::DerivedControlState))?;
    // 描く前の知らせの長方形は、子 (見出し) の下を除いた更新の領域の外接。
    let update = match user.windows.visible_part(hwnd) {
        Some(part) => sake_gdi32::regions::combine_scanline(paint.update.areas(), part.areas(), sake_gdi32::regions::Mode::And).bounds(),
        None => paint.update.bounds(),
    }
    .ok_or(unsupported(API, User32Case::DerivedControlState))?;
    Ok(face::prepaint_bytes(&sender, Canvas { dc: dc.0, client: sake_geom::Size { width, height }, header: list.header, update }))
}
