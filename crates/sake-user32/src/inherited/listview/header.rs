//! 一覧の見出しのウィンドウ (SysHeader32) と列の幅 (LVM_SETCOLUMNWIDTH)。
//!
//! Windows 実機 (guest/dlglist.golden): 見出しは一覧の子で、LVS_NOCOLUMNHEADER の一覧にもある。列の幅を替えると、一覧は
//! 親へ見出しからの HDN_ITEMCHANGINGW と HDN_ITEMCHANGEDW を WM_NOTIFY で送る。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{TRUE, unsupported};
use sake::win::args::{Hwnd, Lparam, MessageNumber, Wparam};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_user32_core::listview::column::{self, Content, Fitting, Sizing, WidthAsk, Widening};

use sake_user32_core::listview::act::Act;
use sake_user32_core::listview::notice::HDN_ITEMCHANGING;
use super::view::{font_of, measure, measure_wide};
use super::{API, notify_from_header, state::state_of, then};
use super::Inherited;
use sake::win::kernel32::codepage;
use sake_gdi32::Hgdi;
use sake_user32_core::listview::face;
use crate::seq::{Effect, Param, Send, Step};
use sake::guest::{Va, le_bytes};
use sake::win::abi::{self, Guest};
use sake_user32_core::listview::layout;
use crate::User;
use crate::cases::User32Case;
use crate::control::SystemClass;
use crate::dialog::{Shape, insert};
use crate::seq;
use crate::{Family, Role};

/// WINDOWPOS の SWP_NOCLIENTSIZE。
const SWP_NOCLIENTSIZE: u32 = 0x0800;

/// 見出しの様式 (WS_CHILD | WS_VISIBLE | HDS_FULLDRAG | HDS_DRAGDROP | HDS_HIDDEN)。
const HEADER_STYLE: u32 = 0x5000_00C8;

/// 一覧 `list` の見出しのウィンドウを作る。
///
/// # 契約
/// - 拒む: 一覧が無いか、ウィンドウを作れなければ `End`
/// - 後: 一覧の子の SysHeader32 を作り、状態に覚える @test(sake::guests dlglist::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ウィンドウを作った後で止まる
pub(super) fn create(ctx: &mut Ctx<'_, '_, User>, list: Hwnd) -> Result<(), End> {
    let window = ctx.dll().window(list.0).ok_or(state("作るウィンドウが無い"))?;
    let (instance, client) = (window.instance, window.client());
    // 見出しはクライアントの左上で、幅はクライアントと同じ、高さは 0 (隠れた見出し)。
    let origin = sake_geom::Rect { left: client.left, top: client.top, right: client.right, bottom: client.top };
    let shape = Shape {
        class: SystemClass::Header,
        style: HEADER_STYLE,
        ex_style: 0,
        window: origin,
        client: origin,
        text: sake::text::Wide::new(Vec::new()),
        family: Family::Child { parent: list, id: 0 },
        role: Role::Guest,
    };
    let header = insert(ctx, instance, shape)?;
    state_of(ctx.dll_mut(), list)?.head = header.0;
    Ok(())
}

/// SysHeader32 の手続き (sakeuser32.dll の HeaderProc)。
///
/// # 契約
/// - 拒む: 描画と壊すときとマウスの位置の問いのほかのメッセージは `UnmeasuredControlMessage`
/// - 後: WM_PAINT は [`paint`]、他は DefWindowProcA と同じ @test(sake::guests dlglist::the_default_host_matches_windows)
pub(crate) fn header_proc(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    match args.1.0 {
        crate::retrieve::WM_PAINT if args.2.0 == 0 => paint(ctx, args.0),
        crate::input::WM_MOUSEMOVE => Ok(Reply::Return(0)),
        layout::HDM_LAYOUT => laid(ctx, args.0, args.3.0),
        // 見出しは消去を自分の描画で済ませて TRUE (guest/listgrow.golden)。
        crate::defproc::WM_ERASEBKGND => Ok(Reply::Return(TRUE)),
        crate::api::WM_NCCALCSIZE | crate::api::WM_MOVE | crate::api::WM_SIZE | crate::defproc::WM_NCPAINT | crate::retrieve::WM_NCHITTEST | crate::retrieve::WM_SETCURSOR | crate::api::WM_DESTROY | crate::api::WM_NCDESTROY | crate::input::WM_WINDOWPOSCHANGING | crate::input::WM_WINDOWPOSCHANGED => super::fallback(ctx, args),
        _ => Err(unsupported("HeaderProc", User32Case::UnmeasuredControlMessage)),
    }
}

/// 見出しの HDM_LAYOUT: HDLAYOUT の長方形の上に見出しを置く形を書いて TRUE。
///
/// # 契約
/// - 拒む: HDLAYOUT か指す先を読み書きできなければ `End`
/// - 後: [`layout::answered`] を書く @test(sake::guests listgrow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 長方形を書いた後で止まる
fn laid(ctx: &mut Ctx<'_, '_, User>, header: Hwnd, given: u32) -> Result<Reply, End> {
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
pub(super) fn placed(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    let list = args.0;
    let Ok([_, _, _, _, _, _, flags]) = ctx.read_or_raise::<[u32; 7]>(Va::new(args.3.0))? else {
        return Err(unsupported(API, User32Case::UnreadableWritableMemory));
    };
    let head = match ctx.dll().inherited.get(&list) {
        Some(Inherited::List(state)) if state.header != 0 && flags & SWP_NOCLIENTSIZE == 0 => Hwnd(state.head),
        _ => return super::fallback(ctx, args),
    };
    let (width, height) = ctx.dll().window(list.0).ok_or(sake::win::state("一覧のウィンドウが無い"))?.client().size();
    let buffer = ctx.heap_alloc_zeroed(layout::BYTES)?.ok_or(unsupported(API, User32Case::ListItemForm))?;
    let words = layout::asked(buffer, sake_geom::Size { width, height });
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(buffer), &le_bytes(&words)).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    let ask = Step::Send(Send { hwnd: head, message: layout::HDM_LAYOUT, wparam: Param::Value(0), lparam: Param::Value(buffer), check: seq::Check::Nothing });
    let mut steps = vec![ask, then(list, Act::Lay(buffer))];
    let client = ctx.dll().window(list.0).ok_or(sake::win::state("一覧のウィンドウが無い"))?.client();
    steps.extend(crate::defproc::position_steps(ctx.dll(), list, flags, client)?);
    seq::answering(ctx, steps, 0)
}

/// HDM_LAYOUT の答えの入れ物 `buffer` を返し、見出しをその所へ置き直す段。
///
/// # 契約
/// - 拒む: 入れ物を読めないか返せなければ `End`
/// - 後: 行の上の高さを覚え、見出しの SetWindowPos の段 @test(sake::guests listgrow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 入れ物を返した後で止まる
pub(super) fn moved(ctx: &mut Ctx<'_, '_, User>, list: Hwnd, buffer: u32) -> Result<Vec<Step>, End> {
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

/// 見出しを一覧のクライアントの上の端に、一覧のフォントの高さで置いて見せる形にする。見出しを置かない一覧は何もしない。
///
/// # 契約
/// - 拒む: 一覧か見出しのウィンドウが無いか、文字を測れなければ `End`
/// - 後: 見出しの長方形と様式を置き、行の上の高さにする @test(sake::guests listshow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — フォントを作った後で止まる
pub(super) fn lay_out(ctx: &mut Ctx<'_, '_, User>, list: Hwnd) -> Result<(), End> {
    let state = state_of(ctx.dll_mut(), list)?;
    if state.headless {
        return Ok(());
    }
    let head = Hwnd(state.head);
    let (_, text_height) = measure(ctx, list, &[])?;
    let height = face::header_height(text_height);
    let client = ctx.dll().window(list.0).ok_or(sake::win::state("一覧のウィンドウが無い"))?.client();
    let placed = face::header_rect(client, height);
    let (user, surfaces, _) = crate::needs::surfaces(ctx);
    user.windows.settle(surfaces, head, placed, placed).ok_or(sake::win::state("見出しのウィンドウが無い"))?;
    let window = user.windows.get_mut(head).ok_or(sake::win::state("見出しのウィンドウが無い"))?;
    window.style = face::laid_style(window.style);
    state_of(ctx.dll_mut(), list)?.header = height;
    Ok(())
}

/// 列か項目を足すかフォントを替えた後: WS_VISIBLE の一覧は見出しを置き直す (他の一覧は見せるときに置く)。
///
/// # 契約
/// - 拒む: [`lay_out`] の拒むもの
/// - 後: WS_VISIBLE なら [`lay_out`] @test(sake::guests listshow::the_default_host_matches_windows)
pub(super) fn relaid(ctx: &mut Ctx<'_, '_, User>, list: Hwnd) -> Result<(), End> {
    if ctx.dll().window(list.0).is_some_and(|window| window.style & crate::api::WS_VISIBLE != 0) {
        lay_out(ctx, list)?;
    }
    Ok(())
}

/// 隠れた一覧の WM_SIZE: 置いた見出しを新しい幅にする。
///
/// # 契約
/// - 拒む: [`lay_out`] の拒むもの
/// - 後: 置いた見出しがあれば置き直して 0 @test(sake::guests listshow::the_default_host_matches_windows)
pub(super) fn resized(ctx: &mut Ctx<'_, '_, User>, list: Hwnd) -> Result<Reply, End> {
    // 作成の WM_SIZE は状態を覚える前に来る。
    if matches!(ctx.dll().inherited.get(&list), Some(Inherited::List(state)) if state.header != 0) {
        lay_out(ctx, list)?;
    }
    Ok(Reply::Return(0))
}

/// 見出しの WM_PAINT: 見せて初めての描画なら自分へ WM_NCPAINT、消去を求められていれば WM_ERASEBKGND を送り、一覧へ描く前の
/// NM_CUSTOMDRAW を送ってから [`draw`] する。
///
/// # 契約
/// - 拒む: [`crate::derived::paint::begin`] の拒むもの、一覧が 0 でない答えを返せば `End`
/// - 後: 上の順の列を始めて 0 @test(sake::guests listgrow::the_default_host_matches_windows)
fn paint(ctx: &mut Ctx<'_, '_, User>, header: Hwnd) -> Result<Reply, End> {
    let list = ctx.dll().parent_of(header).ok_or(sake::win::state("見出しの一覧が無い"))?;
    let (_, painted) = crate::derived::paint::begin(ctx, header)?;
    let mut steps = super::paint::framing(ctx, header)?;
    steps.extend(painted);
    let ask = Send { hwnd: list, message: crate::defproc::WM_NOTIFY, wparam: Param::Value(0), lparam: Param::ListPrepaint(header), check: seq::Check::Equals(0) };
    steps.extend([Step::Send(ask), then(list, Act::DrawHeader(header.0))]);
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, seq::Done::Value(0))
}

/// 列ごとの面と文字を描き、更新の領域を空にする。
///
/// # 契約
/// - 拒む: ANSI にできない文字、[`face::heading_ops`] の拒むもの、描けなければ `End`
/// - 後: ウィンドウの DC に描いて更新の領域を空にする段 @test(sake::guests listshow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — DC を作った後で止まる
pub(super) fn draw(ctx: &mut Ctx<'_, '_, User>, header: Hwnd) -> Result<Vec<Step>, End> {
    let refused = || unsupported("HeaderProc", User32Case::UnmeasuredControlFace);
    let list = ctx.dll().parent_of(header).ok_or(sake::win::state("見出しの一覧が無い"))?;
    let columns = state_of(ctx.dll_mut(), list)?.columns.clone();
    let code_page = ctx.core().code_page;
    let mut texts = Vec::new();
    for column in &columns {
        let text = codepage::ansi(&column.text, code_page).ok_or_else(refused)?;
        let (extent, _) = measure(ctx, list, &text)?;
        texts.push((text, extent.unsigned_abs()));
    }
    let mut headings = Vec::new();
    for (column, (text, extent)) in columns.iter().zip(&texts) {
        headings.push(face::Heading { width: column.width, format: column.format, text, extent: *extent });
    }
    let (_, text_height) = measure(ctx, list, &[])?;
    let font = font_of(ctx, list)?;
    let size = ctx.dll().window(header.0).ok_or(sake::win::state("見出しのウィンドウが無い"))?.client().size();
    let draws = face::heading_ops::<Hgdi>(sake_geom::Size { width: size.0, height: size.1 }, &headings, text_height.unsigned_abs()).ok_or_else(refused)?;
    let whole = sake_gdi32::surface::Region::rect(seq::window_bounds(ctx, header)?);
    let dc = crate::needs::window_dc(ctx, header, Some(whole))?;
    crate::needs::select_font(ctx, dc, font.0);
    crate::needs::draw_look(ctx, dc, &crate::control::look::all(draws))?;
    crate::needs::discard_dc(ctx, dc);
    crate::needs::present(ctx, header);
    Ok(vec![Step::Effect(Effect::Validate(header))])
}

/// LVM_SETCOLUMNWIDTH。無い列は FALSE。
///
/// # 契約
/// - 拒む: 測っていない指定、ANSI の知らせを受ける親、像のある一覧の自動の幅、文字を親に問う項目、一列だけの一覧の
///   LVSCW_AUTOSIZE_USEHEADER は `End`
/// - 後: 親が HDN_ITEMCHANGINGW に 0 を返せば幅を替えて HDN_ITEMCHANGEDW を送り、TRUE @test(sake::guests dlglist::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 知らせを送り始めた後で止まる
pub(super) fn set_width(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, column: u32, lparam: u32) -> Result<Reply, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let asked = column::widening(Widening { count: list.columns.len(), column, unicode: list.unicode, lparam }).map_err(|case| unsupported(API, case))?;
    let width = match asked {
        None => return Ok(Reply::Return(0)),
        Some(WidthAsk::Fixed(width)) => width,
        Some(WidthAsk::Auto) => content_width(ctx, hwnd, column)?,
        Some(WidthAsk::Header) => header_width(ctx, hwnd, column)?,
    };
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let steps = vec![notify_from_header(list, hwnd, HDN_ITEMCHANGING, column, width, seq::Check::Answer), then(hwnd, Act::Resize { column, width })];
    seq::answering(ctx, steps, TRUE)
}

/// LVSCW_AUTOSIZE の幅。
fn content_width(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, column: u32) -> Result<u32, End> {
    let refused = || unsupported(API, User32Case::ListItemForm);
    let list = state_of(ctx.dll_mut(), hwnd)?;
    if list.images.icon.is_some() {
        return Err(refused());
    }
    let texts: Option<Vec<Vec<u16>>> = list.rows.iter().map(|row| row.cell(column).cloned()).collect();
    let mut widest = None;
    for text in texts.ok_or_else(refused)? {
        let (width, _) = measure_wide(ctx, hwnd, &text)?;
        widest = widest.max(Some(width.unsigned_abs()));
    }
    column::auto_width(Content { first: column == 0, widest }).ok_or_else(refused)
}

/// LVSCW_AUTOSIZE_USEHEADER の幅。
fn header_width(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, column: u32) -> Result<u32, End> {
    let refused = || unsupported(API, User32Case::ListItemForm);
    let at = sake::guest::host_len(column);
    let content = content_width(ctx, hwnd, column)?;
    let client = ctx.dll().window(hwnd.0).ok_or(state("一覧のウィンドウが無い"))?.client().size().0;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let heading = list.columns.get(at).map(|one| one.text.clone()).ok_or_else(refused)?;
    let mut widths = Vec::new();
    for one in &list.columns {
        widths.push(one.width);
    }
    let rest = column::last_rest(Sizing { widths: &widths, at, client }).map_err(|case| unsupported(API, case))?;
    let (width, _) = measure_wide(ctx, hwnd, &heading)?;
    column::header_width(Fitting { heading: width.unsigned_abs(), content, rest }).ok_or_else(refused)
}

/// LVM_GETHEADER。
pub(super) fn window_of(user: &mut User, hwnd: Hwnd) -> Result<Reply, End> {
    Ok(Reply::Return(state_of(user, hwnd)?.head))
}

/// LVM_GETSTRINGWIDTHW。
pub(super) fn string_width(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, text: u32) -> Result<Reply, End> {
    let read = match super::text::read(ctx, text, crate::Encoding::Wide)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let (width, _) = measure_wide(ctx, hwnd, &read)?;
    Ok(Reply::Return(width.cast_unsigned()))
}
