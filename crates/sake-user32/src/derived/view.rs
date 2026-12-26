//! RichEdit20A の見える欄: 文書を並べ、縦の棒を付け外しし、枠と文書を描き、フォーカスを受ける。
//!
//! 808 (guest/wizrich.ja-golden・guest/wizlines.ja-golden、体験版 c02c の TRichEditViewer):
//! - 読んだ文書がクライアントの高さ以上なら、EM_STREAMIN の中で最後のエラーを 6 にして、縦の棒を付けて枠を変える (様式の知らせは送らない)。
//!   範囲は 0 から文書の高さ、ページはクライアントの高さより 1 小さい。
//! - WM_PAINT は、最後のエラーを変えずに親へ WM_COMMAND (EN_UPDATE) を送ってから描く。左上の (1, 1) から、黒の文字を白の上に書き、リンクは
//!   0066CC で、文字の升の下から二番目の行に下線を引く。
//! - WM_SETFOCUS は最後のエラーを 5 にして EN_SETFOCUS を送り、(1, 1) に挿入点を置く。WM_KILLFOCUS は最後のエラーを変えずに
//!   EN_KILLFOCUS を送る。

use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::look::{Op, Smoothing};
use sake_gdi32::surface::{Area, Rgb};
use sake_gdi32::Hgdi;
use sake::win::kernel32::codepage;
use crate::User;
use sake::win::{Reply, state};
use super::super::accel::WM_COMMAND;
use super::super::control::edit::EN_UPDATE;
use super::super::frame::WS_VSCROLL;
use super::super::seq::{self, Check, Done, Effect, Param, Send, Step};
use super::super::syscolor::{Color, rgb};
use super::super::{Family, Hwnd, Point, needs, scroll};
use super::document::{self, Laid, Page, Row};
use super::rich::RichText;
use super::RICH_EDIT_20_PROC as API;
use super::paint::Stage;

/// EN_SETFOCUS。
pub(super) const EN_SETFOCUS: u32 = 0x0100;
/// EN_KILLFOCUS。
pub(super) const EN_KILLFOCUS: u32 = 0x0200;
/// クライアントの縁から文書まで。
const MARGIN: i32 = 1;
/// DEFAULT_GUI_FONT (一行の高さは 13 か 14) と既定のフォント (16) の一行の高さの、余裕を持たせた上限。
const TALL_ROW: i32 = 24;
/// DEFAULT_GUI_FONT と既定のフォントの一文字の幅の上限 (高さを越える幅の文字は無い)。
const WIDE_LETTER: i32 = 16;
/// 縦の棒の幅。
const BAR: i32 = super::super::control::SM_CXVSCROLL;
/// リンクの色。
const LINK: Rgb = Rgb { red: 0, green: 0x66, blue: 0xCC };
/// 文字の升の上端から、リンクの下線まで。
const LINK_LINE: i64 = 11;

/// 並べた文書と、その文字と、文字ごとの幅。
struct Sheet {
    letters: Vec<u16>,
    widths: Vec<i32>,
}

/// 測っていない文書を断る。
///
/// # 契約
/// - 後: UnmeasuredRichCharacters @test(sake::wizard wizlines_matches_japanese_windows)
fn unmeasured() -> End {
    unsupported(API, User32Case::UnmeasuredRichCharacters)
}

/// 欄 `hwnd` の文書の文字。
///
/// # 契約
/// - 拒む: 無いウィンドウは内部の不変条件の違反、読めない文字は `End`
/// - 後: 段落の終わりを一つにした文字 @test(sake::wizard wizlines_matches_japanese_windows)
///
/// 篩型で絞らない: 文字はどの値でも (並びを写すだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd) -> Result<Vec<u16>, End>)]
fn letters(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Vec<u16>, End> {
    let text = &ctx.dll().window(hwnd.0).ok_or(state("並べる欄が無い"))?.text;
    Ok(document::letters(text.units()))
}

/// 欄 `hwnd` の文書の文字と、WM_SETFONT の書体 `font` での幅。
///
/// # 契約
/// - 拒む: 読めない文字、高さが [`document::CELL`] でない書体、幅を測っていない文字なら `End`
/// - 後: 段落の終わりを一つにした文字と、その幅 (段落の終わりとタブは 0) @test(sake::wizard wizlines_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 測る DC を作った後で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (選ぶだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Sheet, End>)]
fn sheet(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, font: u32) -> Result<Sheet, End> {
    let letters = letters(ctx, hwnd)?;
    let (cell, widths) = super::widths(ctx, API, font, &letters)?;
    if cell != document::CELL {
        return Err(unsupported(API, User32Case::UnmeasuredRichFont));
    }
    Ok(Sheet { letters, widths })
}

/// 幅 `width` のクライアントに並べる条件。
///
/// # 契約
/// - 後: 左右の [`MARGIN`] を除いた幅と、`rich` が前にも日本語の文書を読んだか @test(sake::wizard wizlines_matches_japanese_windows)
///
/// 篩型で絞らない: 幅はどの値でも (飽和する)
#[flux_rs::spec(fn(RichText, i32) -> Page)]
const fn page(rich: RichText, width: i32) -> Page {
    Page { limit: width.saturating_sub(2 * MARGIN), kept: rich.kept() }
}

/// 欄 `hwnd` の、棒の分を除かないクライアントの幅と高さと、棒があるか。
///
/// # 契約
/// - 拒む: 無いウィンドウと、31 ビットに収まらない大きさは内部の不変条件の違反
/// - 後: その三つ @test(sake::wizard wizlines_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Result<(i32, i32, bool), End>)]
fn room(user: &User, hwnd: Hwnd) -> Result<(i32, i32, bool), End> {
    let window = user.window(hwnd.0).ok_or(state("並べる欄が無い"))?;
    let (width, height) = window.client().size();
    let (width, height) = i32::try_from(width).ok().zip(i32::try_from(height).ok()).ok_or(state("欄の大きさ"))?;
    let barred = window.style & WS_VSCROLL != 0;
    Ok((if barred { width.saturating_add(BAR) } else { width }, height, barred))
}

/// 高さ `height` の文書に、高さ `client` のクライアントで縦の棒が要るか。
///
/// # 契約
/// - 拒む: 棒が要るか測っていない高さ (ページの長さ) は `None`
/// - 後: 文書がページ (クライアントより 1 小さい) より高ければ真、低ければ偽 @kani(user_view_needs_bar)
///
/// 篩型で絞らない: 高さはどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(i32, i32) -> Option<bool>)]
const fn needs_bar(height: i32, client: i32) -> Option<bool> {
    if height >= client {
        Some(true)
    } else if height < client.saturating_sub(1) {
        Some(false)
    } else {
        None
    }
}

/// `rows` 行の、一番長い段落の幅が `widest` を越えない文書が、幅 `width`・高さ `height` の欄に折り返さずに入り、縦の棒が要らないか。
///
/// # 契約
/// - 後: `widest` が左右の [`MARGIN`] の内側に入り、行の数 × [`TALL_ROW`] が `height` より小さければ真 @kani(user_view_roomy) @test(sake::wizard rich20ja_matches_japanese_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (飽和する)
#[must_use]
#[flux_rs::spec(fn(i32, i32, i32, i32) -> bool)]
const fn roomy(rows: i32, widest: i32, width: i32, height: i32) -> bool {
    widest <= width.saturating_sub(2 * MARGIN) && rows.saturating_mul(TALL_ROW) < height
}

/// DEFAULT_GUI_FONT か既定のフォントの欄 `hwnd` の読み終えた文書に、縦の棒が要らないと確かめる。
///
/// # 契約
/// - 拒む: 読めない文字、棒のある欄、一文字の幅を [`WIDE_LETTER`]、タブを [`document::TAB_STOP`] としても [`roomy`] でない文書なら `End`
/// - 後: 何も変えない @test(sake::wizard rich20ja_matches_japanese_windows)
fn undressed(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(), End> {
    let letters = letters(ctx, hwnd)?;
    let (width, height, barred) = room(ctx.dll(), hwnd)?;
    let (mut rows, mut widest) = (0i32, 0i32);
    for paragraph in letters.split(|letter| *letter == document::END) {
        let across = paragraph.iter().fold(0i32, |across, letter| across.saturating_add(if *letter == document::TAB { document::TAB_STOP } else { WIDE_LETTER }));
        rows = rows.saturating_add(1);
        widest = widest.max(across);
    }
    if barred || !roomy(rows, widest, width, height) { Err(unmeasured()) } else { Ok(()) }
}

/// 文書を読み終えた: 棒を付け外しして、読んだバイト数 `read` を返す。
///
/// # 契約
/// - 拒む: [`sheet`]・[`document::lay`]・[`needs_bar`] の拒むもの、DEFAULT_GUI_FONT か既定のフォントなら [`undressed`] の拒むものなら `End`
/// - 後: 文書がクライアントの高さ以上なら縦の棒があり、範囲が 0 から文書の高さ。棒の有り無しが変われば枠を変える列を送る。最後のエラーは ERROR_INVALID_HANDLE @test(sake::wizard wizrich_matches_japanese_windows) @test(sake::wizard wizlines_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 範囲を置いた後で列を始める途中で止まる
///
/// 篩型で絞らない: 数はどの値でも (返すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, RichText, u32) -> Result<Reply, End>)]
pub(super) fn read(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, rich: RichText, read: u32) -> Result<Reply, End> {
    let refused = |case| unsupported(API, case);
    if rich.font() == 0 || needs::is_gui_font(ctx, rich.font()) {
        undressed(ctx, hwnd)?;
        return ctx.fail(WinError::INVALID_HANDLE, read);
    }
    let Sheet { letters, widths } = sheet(ctx, hwnd, rich.font())?;
    let (width, height, barred) = room(ctx.dll(), hwnd)?;
    let whole = document::lay(&letters, &widths, page(rich, width)).map_err(refused)?;
    let bar = needs_bar(whole.height, height).ok_or_else(unmeasured)?;
    if bar {
        let narrow = document::lay(&letters, &widths, page(rich, width.saturating_sub(BAR))).map_err(refused)?;
        let range = super::bar::Extent { max: narrow.height.cast_unsigned(), page: height.saturating_sub(1).cast_unsigned() };
        scroll::hold(ctx, hwnd, range, None)?;
    }
    if bar == barred {
        return ctx.fail(WinError::INVALID_HANDLE, read);
    }
    let style = ctx.dll().window(hwnd.0).ok_or(state("棒を変える欄が無い"))?.style ^ WS_VSCROLL;
    ctx.set_last_error(WinError::INVALID_HANDLE)?;
    let steps = super::edges::restyle_steps(ctx, hwnd, style)?;
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(read))
}

/// 親へ知らせ `code` の WM_COMMAND を送る段。
///
/// # 契約
/// - 拒む: 子でないウィンドウは内部の不変条件の違反
/// - 後: 番号と知らせを組んだ段 @test(sake::wizard wizrich_matches_japanese_windows)
///
/// 篩型で絞らない: 知らせの番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(&User, Hwnd, u32) -> Result<Step, End>)]
pub(super) fn command(user: &User, hwnd: Hwnd, code: u32) -> Result<Step, End> {
    let Some(Family::Child { parent, id }) = user.window(hwnd.0).map(|window| window.family) else {
        return Err(state("子でない欄"));
    };
    Ok(Step::Send(Send { hwnd: parent, message: WM_COMMAND, wparam: Param::Value(id & 0xFFFF | code << 16), lparam: Param::Value(hwnd.0), check: Check::Nothing }))
}

/// 欄 `hwnd` の WM_PAINT。
///
/// # 契約
/// - 拒む: [`super::paint::begin`] と [`command`] の拒むものなら `End`
/// - 後: 消去を求められていれば自分に WM_ERASEBKGND を送り、親へ EN_UPDATE を送り、[`draw`] で描く列を始めて 0 @test(sake::wizard wizrich_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
pub(super) fn paint(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let (whole, mut steps) = super::paint::begin(ctx, hwnd)?;
    let update = command(ctx.dll(), hwnd, EN_UPDATE)?;
    let dc = needs::window_dc(ctx, hwnd, Some(whole))?;
    steps.extend([update, Step::Derived { hwnd, dc, stage: Stage::Document }, Step::Effect(Effect::Validate(hwnd))]);
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// 欄 `hwnd` の文書を DC `dc` に描く。
///
/// # 契約
/// - 拒む: [`sheet`]・[`document::lay`]・[`document::links`]・[`needs::draw_look`] の拒むものなら `End`
/// - 後: 全体を COLOR_WINDOW で塗り、見える行の文字と、リンクの下線を描いた @test(sake::wizard wizrich_matches_japanese_windows) @test(sake::wizard wizlines_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, RichText, Hgdi) -> Result<(), End>)]
pub(super) fn draw(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, rich: RichText, dc: Hgdi) -> Result<(), End> {
    let refused = |case| unsupported(API, case);
    let Sheet { letters, widths } = sheet(ctx, hwnd, rich.font())?;
    let bounds = seq::window_bounds(ctx, hwnd)?;
    let (width, _, barred) = room(ctx.dll(), hwnd)?;
    let Laid { rows, .. } = document::lay(&letters, &widths, page(rich, if barred { width.saturating_sub(BAR) } else { width })).map_err(refused)?;
    let links = if rich.finds_links() { document::links(&letters).map_err(refused)? } else { Vec::new() };
    needs::select_font(ctx, dc, rich.font());
    let code_page = ctx.core().code_page;
    let mut ops = vec![Op::Fill(bounds, rgb(Color::Window))];
    for Row { head, count, cell } in rows {
        let top = i64::from(MARGIN).saturating_add(i64::from(cell));
        if top >= bounds.bottom {
            break;
        }
        let end = head.saturating_add(count);
        let (mut at, mut x) = (head, 0i32);
        while at < end {
            let link = links.iter().find(|link| link.contains(&at));
            let next = link.map(|link| link.end).absent_with(Absent::NotFound, || links.iter().map(|link| link.start).find(|start| *start > at).absent(Absent::NotFound, end)).min(end);
            let run = letters.get(at..next).absent_default(Absent::PastEnd);
            let words = run.iter().take_while(|letter| **letter != u16::from(b'\t')).count();
            let left = i64::from(MARGIN).saturating_add(i64::from(x));
            for width in widths.get(at..at.saturating_add(words)).absent_default(Absent::PastEnd) {
                x = x.checked_add(*width).ok_or_else(unmeasured)?;
            }
            let color = if link.is_some() { LINK } else { rgb(Color::WindowText) };
            if let Some(text) = run.get(..words).filter(|text| !text.is_empty()) {
                ops.push(Op::Text((left, top), codepage::ansi(text, code_page).ok_or_else(unmeasured)?, color, Smoothing::Font));
            }
            if link.is_some() {
                let line = top.saturating_add(LINK_LINE);
                ops.push(Op::Fill(Area { left, top: line, right: i64::from(MARGIN).saturating_add(i64::from(x)), bottom: line.saturating_add(1) }, LINK));
            }
            at = at.saturating_add(words);
            if at < next {
                x = document::tab_after(x).ok_or_else(unmeasured)?;
                at = at.saturating_add(1);
            }
        }
    }
    needs::draw_look(ctx, dc, &ops)
}

/// 見える欄 `hwnd` の WM_NCPAINT: 縁と縦の棒を描く。
///
/// # 契約
/// - 拒む: 範囲の無い棒と、[`super::bar::frame`] の拒むものなら `End`
/// - 後: 親の面の、ウィンドウの長方形のうちクライアントの外を描き、0。最後のエラーは変えない @test(sake::wizard wizrich_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
pub(super) fn frame(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let refuse = || unsupported(API, User32Case::UnmeasuredControlFace);
    let window = ctx.dll().window(hwnd.0).ok_or(state("枠を描く欄が無い"))?;
    let bar = if window.style & WS_VSCROLL != 0 { Some(scroll::held(window).ok_or_else(refuse)?) } else { None };
    let whole = super::outline(ctx.dll(), hwnd)?;
    let ops = super::bar::frame(whole, bar).ok_or_else(refuse)?;
    let dc = needs::frame_dc(ctx, hwnd, whole)?;
    needs::draw_look(ctx, dc, &ops)?;
    needs::discard_dc(ctx, dc);
    super::paint::present(ctx, hwnd);
    Ok(Reply::Return(0))
}

/// 欄 `hwnd` の WM_SETFOCUS (`gained`) か WM_KILLFOCUS。
///
/// # 契約
/// - 拒む: [`command`] の拒むものなら `End`
/// - 後: 得たときは最後のエラーを ERROR_ACCESS_DENIED にし、挿入点を (1, 1) に置いて EN_SETFOCUS を送る。失ったときは EN_KILLFOCUS を送って挿入点を消し、最後のエラーを 0 にする。どちらも 0 @test(sake::wizard wizrich_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 挿入点を替えた後で列を始める途中で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, bool) -> Result<Reply, End>)]
pub(super) fn focus(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, gained: bool) -> Result<Reply, End> {
    let thread = ctx.thread();
    let caret = ctx.dll_mut().carets.entry(thread).or_default();
    if gained {
        caret.show(hwnd, Point { x: MARGIN, y: MARGIN });
        ctx.set_last_error(WinError::ACCESS_DENIED)?;
    } else {
        caret.forget(hwnd);
    }
    let told = command(ctx.dll(), hwnd, if gained { EN_SETFOCUS } else { EN_KILLFOCUS })?;
    let steps = if gained { vec![told] } else { vec![told, Step::Succeed] };
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// 欄 `hwnd` の行の数 (EM_GETLINECOUNT) か、`index` 番目の行の頭 (EM_LINEINDEX)。
///
/// # 契約
/// - 拒む: 二つ目からの段落の行の頭 (Windows で測っていない) と、[`sheet`]・[`document::lay`] の拒むものなら `End`
/// - 後: `index` が無ければ行の数、有れば行の頭の文字の位置で、無い行は -1 @test(sake::wizard wizlines_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 測る DC を作った後で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, RichText, Option<u32>) -> Result<Reply, End>)]
pub(super) fn lines(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, rich: RichText, index: Option<u32>) -> Result<Reply, End> {
    let Sheet { letters, widths } = sheet(ctx, hwnd, rich.font())?;
    let (width, _, barred) = room(ctx.dll(), hwnd)?;
    let laid = document::lay(&letters, &widths, page(rich, if barred { width.saturating_sub(BAR) } else { width })).map_err(|case| unsupported(API, case))?;
    let Some(index) = index else {
        return u32::try_from(laid.rows.len()).map(Reply::Return).map_err(|_| unmeasured());
    };
    match usize::try_from(index).ok().and_then(|index| laid.rows.get(index)) {
        None => Ok(Reply::Return(u32::MAX)),
        Some(row) if letters.get(..row.head).is_some_and(|before| !before.contains(&0x0D)) => u32::try_from(row.head).map(Reply::Return).map_err(|_| unmeasured()),
        Some(_) => Err(unmeasured()),
    }
}

#[cfg(kani)]
mod proofs;
