//! 見える一覧の大きさが替わったときの見出しの置き直し (HDM_LAYOUT と SetWindowPos。guest/listgrow.golden)。

use sake_user32_core::listview::bars::Occasion;
use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{TRUE, unsupported};
use sake::win::args::{Hwnd, Lparam, MessageNumber, Wparam};
use sake::win::ctx::Ctx;
use sake_user32_core::listview::act::Act;
use sake_user32_core::listview::face;
use sake_user32_core::listview::layout;

use super::super::view::measure;
use super::super::{API, Inherited, state::state_of, then};
use crate::User;
use crate::cases::User32Case;
use crate::seq::{self, Param, Send, Step};

/// WINDOWPOS の SWP_SHOWWINDOW。
const SWP_SHOWWINDOW: u32 = 0x0040;

/// WINDOWPOS の SWP_NOCLIENTSIZE。
const SWP_NOCLIENTSIZE: u32 = 0x0800;

/// 見出しの HDM_LAYOUT: HDLAYOUT の長方形の上に見出しを置く形を書いて TRUE。
///
/// # 契約
/// - 拒む: HDLAYOUT か指す先を読み書きできなければ `End`
/// - 後: [`layout::answered`] を書く @test(sake::guests listgrow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 長方形を書いた後で止まる
pub(super) fn laid(ctx: &mut Ctx<'_, '_, User>, header: Hwnd, given: u32) -> Result<Reply, End> {
    let unreadable = || unsupported("HeaderProc", User32Case::UnreadableWritableMemory);
    let list = ctx.dll().parent_of(header).ok_or(sake::win::state("見出しの一覧が無い"))?;
    let (_, text_height) = measure(ctx, list, &[])?;
    let Ok([rect, position]) = ctx.read_or_raise::<[u32; 2]>(Va::new(given))? else { return Err(unreadable()) };
    let Ok([left, top, right, bottom]) = ctx.read_or_raise::<[u32; 4]>(Va::new(rect))? else { return Err(unreadable()) };
    let area = sake_geom::Rect { left: left.cast_signed(), top: top.cast_signed(), right: right.cast_signed(), bottom: bottom.cast_signed() };
    let (below, words) = layout::answered(area, face::header_height(text_height));
    let below = [below.left, below.top, below.right, below.bottom].map(i32::cast_unsigned);
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(rect), &le_bytes(&below)).or_unsupported("HeaderProc", User32Case::UnreadableWritableMemory)?;
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(position), &le_bytes(&words)).or_unsupported("HeaderProc", User32Case::UnreadableWritableMemory)?;
    Ok(Reply::Return(TRUE))
}

/// 見える一覧の WM_WINDOWPOSCHANGED: クライアントの大きさが替わり見出しを置いていれば、HDM_LAYOUT の答えの所へ見出しを置き直してから、
/// 既定の処理の WM_MOVE と WM_SIZE を送る。他は既定の処理。
///
/// # 契約
/// - 拒む: WINDOWPOS を読めないか、ゲストのメモリが足りなければ `End`
/// - 後: 上の順の列を始めて 0 @test(sake::guests listgrow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 入れ物を取った後で止まる
pub(in crate::inherited::listview) fn placed(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    let list = args.0;
    let Ok([_, _, _, _, _, _, flags]) = ctx.read_or_raise::<[u32; 7]>(Va::new(args.3.0))? else {
        return Err(unsupported(API, User32Case::UnreadableWritableMemory));
    };
    // 見せた一覧は、スクロールバーの範囲を今の中身に合わせる。
    if flags & SWP_SHOWWINDOW != 0 {
        let steps = vec![then(list, Act::Bars(Occasion::Shown))];
        return seq::answering(ctx, steps, 0);
    }
    let head = match ctx.dll().inherited.get(&list) {
        Some(Inherited::List(state)) if state.header != 0 && flags & SWP_NOCLIENTSIZE == 0 => Hwnd(state.head),
        _ => return super::super::fallback(ctx, args),
    };
    let mut steps = relaying(ctx, list, head)?;
    let client = ctx.dll().window(list.0).ok_or(sake::win::state("一覧のウィンドウが無い"))?.client();
    steps.extend(crate::defproc::position_steps(ctx.dll(), list, flags, client)?);
    seq::answering(ctx, steps, 0)
}

/// 一覧 `list` の今のクライアントの大きさを見出し `head` へ HDM_LAYOUT で尋ね、その所へ置き直す段。
///
/// # 契約
/// - 拒む: 一覧が無いか、ゲストのメモリが足りなければ `End`
/// - 後: 入れ物を取り、問いと [`moved`] の段 @test(sake::guests listgrow::the_default_host_matches_windows) @test(sake::guests listscroll::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 入れ物を取った後で止まる
pub(in crate::inherited::listview) fn relaying(ctx: &mut Ctx<'_, '_, User>, list: Hwnd, head: Hwnd) -> Result<Vec<Step>, End> {
    let (width, height) = ctx.dll().window(list.0).ok_or(sake::win::state("一覧のウィンドウが無い"))?.client().size();
    let buffer = ctx.heap_alloc_zeroed(layout::BYTES)?.ok_or(unsupported(API, User32Case::ListItemForm))?;
    let words = layout::asked(buffer, sake_geom::Size { width, height });
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(buffer), &le_bytes(&words)).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    let ask = Step::Send(Send { hwnd: head, message: layout::HDM_LAYOUT, wparam: Param::Value(0), lparam: Param::Value(buffer), check: seq::Check::Nothing });
    Ok(vec![ask, then(list, Act::Lay(buffer))])
}

/// HDM_LAYOUT の答えの入れ物 `buffer` を返し、見出しをその所へ置き直す段。
///
/// # 契約
/// - 拒む: 入れ物を読めないか返せなければ `End`
/// - 後: 行の上の高さを覚え、見出しの SetWindowPos の段 @test(sake::guests listgrow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 入れ物を返した後で止まる
pub(in crate::inherited::listview) fn moved(ctx: &mut Ctx<'_, '_, User>, list: Hwnd, buffer: u32) -> Result<Vec<Step>, End> {
    let Ok(words) = ctx.read_or_raise::<[u32; layout::WORDS]>(Va::new(buffer))? else {
        return Err(unsupported(API, User32Case::UnreadableWritableMemory));
    };
    if !ctx.heap_free(buffer) {
        return Err(sake::win::state("見出しの入れ物を返せない"));
    }
    let client = ctx.dll().window(list.0).ok_or(sake::win::state("一覧のウィンドウが無い"))?.client();
    let place = layout::placed(words, client);
    let state = state_of(ctx.dll_mut(), list)?;
    let head = Hwnd(state.head);
    state.header = place.given[3].unsigned_abs();
    Ok(crate::child::shift::moving(ctx, head, place.given, place.flags, place.target))
}
