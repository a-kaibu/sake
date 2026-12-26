//! EDIT の手続きを受け継いだ、読むだけの複数行の入力欄 (体験版 c02c の「インストール準備完了」のページの TMemo)。
//!
//! 日本語版 Windows 実機 (808、guest/wizmemo.ja-golden、Common-Controls 6):
//! - WM_CREATE は親に何も送らず 1。WM_SETFONT の後の余白は左が 3、右が 1。書式の長方形は、クライアントの 1 の内側から余白を除いたもの。
//! - 行は CR LF で分かれ、升の高さずつ下に並ぶ。位置と長さは文字で数える (WM_GETTEXTLENGTH だけがバイト)。
//! - 隠れた欄の EM_REPLACESEL は、最後のエラーを 0 にして親に EN_UPDATE と EN_CHANGE を送り、挿入点を差し込んだ字の後ろに置く。
//! - 様式の棒はいつも見え、範囲は、横が一番長い行の幅まで、縦が最後の行の番号まで。入るなら動かせず、灰色の矢印で現れる。
//! - 選びが動くと、最後のエラーは ERROR_ACCESS_DENIED になる。動かなければ変わらない。
//! - 選んだ行は、行の終わりの 1 右まで COLOR_HIGHLIGHT で塗る。何も無い最後の行は塗らない。

use sake_geom::Size;
use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::guest::Va;
use sake::win::args::{Lparam, MessageNumber, Wparam};
use sake::win::api::{TRUE, unsupported};
use crate::cases::User32Case;
use sake::text::Wide;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::Hgdi;
use sake_gdi32::look::{Op, Smoothing};
use sake_gdi32::surface::Area;
use sake::win::kernel32::codepage;
use crate::User;
use sake::win::{Reply, state};
use super::super::super::api::{WM_CREATE, WM_DESTROY, WM_MOVE, WM_NCCALCSIZE, WM_NCDESTROY, WM_SIZE, WM_UAHDESTROYWINDOW};
use super::super::super::control::edit::{EM_GETLIMITTEXT, EM_GETSEL, EN_CHANGE, EN_UPDATE};
use super::super::super::control::{SM_CXVSCROLL, WM_GETDLGCODE, WM_GETFONT, WM_SETFONT};
use super::super::super::defproc::{WM_NCPAINT, WM_SETTEXT, WM_SHOWWINDOW, def_window_proc_a, point};
use super::super::super::hit::HTCLIENT;
use super::super::super::input::{WM_KEYUP, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::super::retrieve::{WM_NCHITTEST, WM_PAINT};
use super::super::super::seq::{self, Done, Step, WM_IME_SETCONTEXT, WM_KILLFOCUS, WM_SETFOCUS};
use super::super::super::syscolor::{Color, rgb};
use super::super::super::wintext::{WM_GETTEXT, WM_GETTEXTLENGTH};
use super::super::super::{Hwnd, Point, Rect, family, needs, scroll};
use super::super::bar::{self, Extent};
use super::super::ink::{self, area};
use super::super::rich::{EM_GETMODIFY, EM_LIMITTEXT, EM_SETMODIFY};
use super::super::view::command;
use super::super::{Derived, EDIT_PROC as API};
use super::{CELL, EM_GETMARGINS, EM_GETPASSWORDCHAR, EM_GETRECT, EM_POSFROMCHAR, EM_SETSEL, Field, NO_MEMO_LIMIT, VK_RETURN};

/// EM_GETLINECOUNT。
const EM_GETLINECOUNT: u32 = 0x00BA;
/// EM_LINEINDEX。
const EM_LINEINDEX: u32 = 0x00BB;
/// EM_LINELENGTH。
const EM_LINELENGTH: u32 = 0x00C1;
/// EM_REPLACESEL。
const EM_REPLACESEL: u32 = 0x00C2;
/// EM_LINEFROMCHAR。
const EM_LINEFROMCHAR: u32 = 0x00C9;
/// EM_GETFIRSTVISIBLELINE。
const EM_GETFIRSTVISIBLELINE: u32 = 0x00CE;
/// DLGC_WANTARROWS | DLGC_WANTALLKEYS | DLGC_HASSETSEL | DLGC_WANTCHARS。
const MEMO_CODE: u32 = 0x008D;
/// 縁の太さ (WS_EX_CLIENTEDGE)。
const EDGE: i64 = 2;
/// HTGROWBOX。二つの棒の間の角。
const HTGROWBOX: u32 = 4;
/// HTVSCROLL。
const HTVSCROLL: u32 = 7;
/// 行の終わり。
const LINE_END: [u16; 2] = [0x0D, 0x0A];

/// 測っていない複数行の欄を断る。
///
/// # 契約
/// - 後: UnmeasuredField @test(sake::wizard wizmemo_matches_japanese_windows)
fn unmeasured() -> End {
    unsupported(API, User32Case::UnmeasuredField)
}

/// 一つの行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Span {
    /// 始めの文字の位置。
    head: usize,
    /// 行の終わりを除いた文字の数。
    count: usize,
}

/// 欄の文字を行に分けたもの。
struct Sheet {
    letters: Vec<u16>,
    widths: Vec<i32>,
    /// 行 (少なくとも一つ)。
    lines: Vec<Span>,
}

/// 文字 `letters` の行。
///
/// # 契約
/// - 拒む: CR LF の他の制御の文字 (並べ方を測っていない) があれば `None`
/// - 後: CR LF で分けた行で、終わりが CR LF なら最後は何も無い行 @test(lines_end_at_every_pair)
///
/// 篩型で絞らない: 文字はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&[u16]) -> Option<Vec<Span>>)]
fn lines(letters: &[u16]) -> Option<Vec<Span>> {
    let mut lines = Vec::new();
    let mut head = 0usize;
    loop {
        let rest = letters.get(head..)?;
        let end = rest.array_windows::<2>().position(|pair| *pair == LINE_END);
        let count = end.absent(Absent::NotFound, rest.len());
        if rest.get(..count)?.iter().any(|letter| *letter < 0x20) {
            return None;
        }
        lines.push(Span { head, count });
        if end.is_none() {
            return Some(lines);
        }
        head = head.checked_add(count)?.checked_add(LINE_END.len())?;
    }
}

impl Sheet {
    /// 位置 `at` の文字のある行の番号。
    ///
    /// # 契約
    /// - 後: 始めの位置が `at` 以下の最後の行。文字の後ろなら最後の行 @test(sake::wizard wizmemo_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, usize) -> usize)]
    fn line_at(&self, at: usize) -> usize {
        self.lines.iter().rposition(|line| line.head <= at).absent(Absent::NotFound, 0)
    }

    /// 位置 `at` の、行の中の左端。
    ///
    /// # 契約
    /// - 拒む: 行の終わりの文字と桁あふれは `None`
    /// - 後: 行の始めからそこまでの文字の幅の和 @test(sake::wizard wizmemo_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, usize) -> Option<i32>)]
    fn left_of(&self, at: usize) -> Option<i32> {
        let line = self.lines.get(self.line_at(at))?;
        if at > line.head.checked_add(line.count)? {
            return None;
        }
        self.widths.get(line.head..at)?.iter().try_fold(0i32, |x, width| x.checked_add(*width))
    }

    /// 横と縦の棒の範囲。
    ///
    /// # 契約
    /// - 拒む: 桁あふれは `None`
    /// - 後: 横は一番長い行の幅まで、縦は最後の行の番号までで、ページはどちらも全体 @test(sake::wizard wizmemo_matches_japanese_windows)
    #[flux_rs::spec(fn(&Self) -> Option<[Extent; 2]>)]
    fn extents(&self) -> Option<[Extent; 2]> {
        let mut widest = 0i32;
        for line in &self.lines {
            widest = widest.max(self.left_of(line.head.checked_add(line.count)?)?);
        }
        let whole = |max: u32| Some(Extent { max, page: max.checked_add(1)? });
        Some([whole(u32::try_from(widest).ok()?)?, whole(u32::try_from(self.lines.len()).ok()?.checked_sub(1)?)?])
    }
}

/// 欄 `hwnd` の文字 `text` を並べる。
///
/// # 契約
/// - 拒む: [`lines`] の拒む文字、WM_SETFONT の前の文字、升の高さが [`CELL`] でない書体なら `End`
/// - 後: 文字と幅と行 @test(sake::wizard wizmemo_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 測る DC を作った後で止まる
///
/// 篩型で絞らない: 文字はどの値でも (読めなければ断る)
#[flux_rs::spec(fn(&mut Ctx<User>, Field, &Wide) -> Result<Sheet, End>)]
fn sheet(ctx: &mut Ctx<'_, '_, User>, field: Field, text: &Wide) -> Result<Sheet, End> {
    let letters = text.units().to_vec();
    let lines = lines(&letters).ok_or_else(unmeasured)?;
    if letters.is_empty() {
        return Ok(Sheet { letters, widths: Vec::new(), lines });
    }
    let (cell, widths) = if field.font == 0 { return Err(unmeasured()) } else { super::super::widths(ctx, API, field.font, &letters)? };
    if cell == CELL { Ok(Sheet { letters, widths, lines }) } else { Err(unmeasured()) }
}

/// 今の文字を並べる。
///
/// # 契約
/// - 拒む: [`sheet`] の拒むもの。無いウィンドウは内部の不変条件の違反
/// - 後: [`sheet`] の答え @test(sake::wizard wizmemo_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 測る DC を作った後で止まる
fn current(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, field: Field) -> Result<Sheet, End> {
    let text = ctx.dll().window(hwnd.0).ok_or(state("並べる入力欄が無い"))?.text.clone();
    sheet(ctx, field, &text)
}

/// 欄 `hwnd` のクライアントの、縁の 1 の内側。
///
/// # 契約
/// - 拒む: 無いウィンドウは内部の不変条件の違反
/// - 後: 1 ずつ内側の長方形 @test(sake::wizard wizmemo_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Result<Area, End>)]
pub(in crate::derived) fn inside(user: &User, hwnd: Hwnd) -> Result<Area, End> {
    let (width, height) = user.window(hwnd.0).ok_or(state("描く入力欄が無い"))?.client().size();
    Ok(Area { left: 1, top: 1, right: i64::from(width).saturating_sub(1), bottom: i64::from(height).saturating_sub(1) })
}

/// 大きさ (`width`, `height`) のクライアントの、余白 `margins` の欄の書式の長方形 (左・上・右・下)。
///
/// # 契約
/// - 拒む: 高さか幅の残らない欄は `None`
/// - 後: 1 の内側から、左右の余白を除いたもの @kani(user_memo_format)
///
/// 篩型で絞らない: 大きさはどの値でも (入らないものは断る)
#[must_use]
#[flux_rs::spec(fn((i32, i32), u32) -> Option<[i32; 4]>)]
const fn format((width, height): (i32, i32), margins: u32) -> Option<[i32; 4]> {
    let left = (margins & 0xFFFF).cast_signed().saturating_add(1);
    let right = width.saturating_sub(1).saturating_sub((margins >> 16).cast_signed());
    let bottom = height.saturating_sub(1);
    if left < right && 1 < bottom { Some([left, 1, right, bottom]) } else { None }
}

/// 欄 `hwnd` の書式の長方形。
///
/// # 契約
/// - 拒む: [`format`] の拒む大きさなら `End`
/// - 後: [`format`] の答え @test(sake::wizard wizmemo_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd, Field) -> Result<[i32; 4], End>)]
fn room(user: &User, hwnd: Hwnd, field: Field) -> Result<[i32; 4], End> {
    let (width, height) = user.window(hwnd.0).ok_or(state("並べる入力欄が無い"))?.client().size();
    let size = i32::try_from(width).ok().zip(i32::try_from(height).ok()).ok_or_else(unmeasured)?;
    format(size, field.margins).ok_or_else(unmeasured)
}

/// 欄 `hwnd` の文字を `text`、状態を `field` にし、棒の範囲を置き直す。
///
/// # 契約
/// - 拒む: [`sheet`] の拒むものと、書式の長方形に入らない文字 (動かせる棒と送りを測っていない) なら `End`
/// - 後: 文字・状態・範囲を替えた @test(sake::wizard wizmemo_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 範囲を置いた後で止まる
///
/// 篩型で絞らない: 文字はどの並びでも (入るかは並べてから確かめる)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Field, Wide) -> Result<(), End>)]
fn rewrite(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, field: Field, text: Wide) -> Result<(), End> {
    let sheet = sheet(ctx, field, &text)?;
    let [horizontal, vertical] = sheet.extents().ok_or_else(unmeasured)?;
    let [left, top, right, bottom] = room(ctx.dll(), hwnd, field)?;
    let tall = i32::try_from(sheet.lines.len()).ok().and_then(|lines| lines.checked_mul(CELL)).ok_or_else(unmeasured)?;
    if !i32::try_from(horizontal.max).is_ok_and(|widest| widest <= right.saturating_sub(left)) || tall > bottom.saturating_sub(top) {
        return Err(unmeasured());
    }
    scroll::hold(ctx, hwnd, vertical, Some(horizontal))?;
    ctx.dll_mut().windows.get_mut(hwnd).ok_or(state("替える入力欄が無い"))?.text = text;
    super::super::adopt(ctx, hwnd, Derived::Edit(field))
}

/// 隠れた欄 `hwnd` の選びの所へ、番地 `text` の文字列を差し込む (EM_REPLACESEL、取り消しには残さない)。
///
/// # 契約
/// - 拒む: 見える欄、選んだ文字のある欄、何も無い文字列、[`rewrite`] の拒むものなら `End`。読めなければ access violation
/// - 後: 差し込んだ字の後ろが挿入点で、替えた印が付き、最後のエラーを 0 にして親へ EN_UPDATE と EN_CHANGE を送って 1 を返す列を始める @test(sake::wizard wizmemo_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字を替えた後で列を始める途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Field, u32) -> Result<Reply, End>)]
fn insert(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, field: Field, text: u32) -> Result<Reply, End> {
    let added = match super::super::super::control::messages::control_text(ctx, API, text)? {
        Ok(added) => added,
        Err(reply) => return Ok(reply),
    };
    if family::shown(ctx.dll(), hwnd) || field.from != field.selected || added.is_empty() {
        return Err(unmeasured());
    }
    let added = super::super::super::wintext::title(ctx, &added)?;
    let old = &ctx.dll().window(hwnd.0).ok_or(state("差し込む入力欄が無い"))?.text;
    let mut letters = old.units().to_vec();
    let at = usize::from(field.selected);
    let tail = letters.split_off(at.min(letters.len()));
    letters.extend(added.into_units());
    let caret = u16::try_from(letters.len()).map_err(|_| unmeasured())?;
    letters.extend(tail);
    let text = Wide::new(letters);
    rewrite(ctx, hwnd, Field { from: caret, selected: caret, modified: true, ..field }, text)?;
    let steps = vec![Step::Succeed, command(ctx.dll(), hwnd, EN_UPDATE)?, command(ctx.dll(), hwnd, EN_CHANGE)?];
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 文字が `letters` 個の欄の、EM_SETSEL の後の選び (始めと終わり)。
///
/// # 契約
/// - 拒む: 一つの位置 (文字の後ろまで) か全てでない選びは `None`
/// - 後: 同じ二つの位置ならそこ、0 と -1 なら全て @kani(user_memo_selects)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u16, u32, u32) -> Option<(u16, u16)>)]
const fn chosen(letters: u16, wparam: u32, lparam: u32) -> Option<(u16, u16)> {
    if wparam == 0 && lparam == u32::MAX {
        return Some((0, letters));
    }
    let [low, high, 0, 0] = wparam.to_le_bytes() else { return None };
    let at = u16::from_le_bytes([low, high]);
    if wparam == lparam && at <= letters { Some((at, at)) } else { None }
}

/// 欄 `hwnd` の EM_SETSEL。
///
/// # 契約
/// - 拒む: フォーカスのある欄と、[`chosen`] の拒むものなら `End`
/// - 後: 選びを替えて 1。動けば最後のエラーを ERROR_ACCESS_DENIED にし、動かなければ変えない @test(sake::wizard wizmemo_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 選びを替えた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Field, u32, u32) -> Result<Reply, End>)]
fn select(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, field: Field, wparam: u32, lparam: u32) -> Result<Reply, End> {
    let text = &ctx.dll().window(hwnd.0).ok_or(state("選ぶ入力欄が無い"))?.text;
    let letters = u16::try_from(text.units().len()).map_err(|_| unmeasured())?;
    let (from, selected) = chosen(letters, wparam, lparam).filter(|_| !field.active).ok_or_else(unmeasured)?;
    if (from, selected) == (field.from, field.selected) {
        return Ok(Reply::Return(TRUE));
    }
    super::super::adopt(ctx, hwnd, Derived::Edit(Field { selected, from, ..field }))?;
    ctx.fail(WinError::ACCESS_DENIED, TRUE)
}

/// 状態だけで決まるメッセージの答え。
///
/// # 契約
/// - 拒む: 測っていないメッセージは `None`
/// - 後: EM_GETSEL は下の語が始めで上の語が終わり、EM_GETLIMITTEXT・EM_GETMODIFY・EM_GETMARGINS・WM_GETFONT は覚えた値、WM_GETDLGCODE は 0x8D、WM_DESTROY は 1、EM_GETPASSWORDCHAR・EM_GETFIRSTVISIBLELINE・Enter の WM_KEYUP・WM_MOVE・WM_SHOWWINDOW・他の破棄のメッセージは 0 @kani(user_memo_answers)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(Field, u32, u32, u32) -> Option<u32>)]
const fn answer(field: Field, message: u32, wparam: u32, lparam: u32) -> Option<u32> {
    match (message, wparam, lparam) {
        (EM_GETSEL, 0, 0) => {
            let ([a, b], [c, d]) = (field.from.to_le_bytes(), field.selected.to_le_bytes());
            Some(u32::from_le_bytes([a, b, c, d]))
        }
        (EM_GETLIMITTEXT, 0, 0) => Some(field.limit),
        (EM_GETMODIFY, 0, 0) => Some(if field.modified { 1 } else { 0 }),
        (EM_GETMARGINS, 0, 0) => Some(field.margins),
        (WM_GETFONT, 0, 0) => Some(field.font),
        (WM_GETDLGCODE, 0, 0) => Some(MEMO_CODE),
        (WM_DESTROY, 0, 0) => Some(1),
        (EM_GETPASSWORDCHAR | EM_GETFIRSTVISIBLELINE | WM_UAHDESTROYWINDOW | WM_NCDESTROY, 0, 0) | (WM_KEYUP, VK_RETURN, _) | (WM_MOVE | WM_SHOWWINDOW, _, _) => Some(0),
        _ => None,
    }
}

/// 点 `point` の、ウィンドウの長方形が `window`、クライアントが `client` の欄の当たり。
///
/// # 契約
/// - 拒む: 縁と、測っていない横の棒は `None`
/// - 後: クライアントは HTCLIENT、縦の棒は HTVSCROLL、二つの棒の間の角は HTGROWBOX @kani(user_memo_hit)
///
/// 篩型で絞らない: 座標はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(Point, Rect) -> Option<u32>)]
const fn hit(point: Point, client: Rect) -> Option<u32> {
    let across = point.x >= client.left && point.x < client.right;
    let down = point.y >= client.top && point.y < client.bottom;
    let bar = point.x >= client.right && point.x < client.right.saturating_add(SM_CXVSCROLL);
    let below = point.y >= client.bottom && point.y < client.bottom.saturating_add(SM_CXVSCROLL);
    match (across, down, bar, below) {
        (true, true, _, _) => Some(HTCLIENT),
        (_, true, true, _) => Some(HTVSCROLL),
        (_, _, true, true) => Some(HTGROWBOX),
        _ => None,
    }
}

/// 行を数えるか、文字の位置を尋ねるメッセージの答え。
///
/// # 契約
/// - 拒む: 行の終わりの文字の位置、-1 の EM_LINELENGTH と EM_LINEFROMCHAR (Windows で測っていない) は `None`
/// - 後: EM_GETLINECOUNT は行の数、EM_LINEINDEX は行の始め (-1 は挿入点の行、無い行は -1)、EM_LINELENGTH はその位置の行の文字の数、EM_LINEFROMCHAR は行の番号、EM_POSFROMCHAR は下の語が左端で上の語が上端 (文字の後ろは -1) @test(sake::wizard wizmemo_matches_japanese_windows)
///
/// 篩型で絞らない: 語はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Sheet, Field, u32, u32) -> Option<u32>)]
fn placed(sheet: &Sheet, field: Field, message: u32, wparam: u32) -> Option<u32> {
    let at = usize::try_from(wparam).ok()?;
    let number = |value: usize| u32::try_from(value).ok();
    match message {
        EM_GETLINECOUNT => number(sheet.lines.len()),
        EM_LINEINDEX => {
            let line = if wparam == u32::MAX { sheet.line_at(usize::from(field.selected)) } else { at };
            sheet.lines.get(line).map(|line| number(line.head)).absent(Absent::PastEnd, Some(u32::MAX))
        }
        EM_LINELENGTH if wparam != u32::MAX => number(sheet.lines.get(sheet.line_at(at))?.count),
        EM_LINEFROMCHAR if wparam != u32::MAX => number(sheet.line_at(at)),
        EM_POSFROMCHAR if at >= sheet.letters.len() => Some(u32::MAX),
        EM_POSFROMCHAR if !LINE_END.contains(sheet.letters.get(at)?) => {
            let Point { x, y } = spot(sheet, field, at)?;
            let ([a, b], [c, d]) = (i16::try_from(x).ok()?.to_le_bytes(), i16::try_from(y).ok()?.to_le_bytes());
            Some(u32::from_le_bytes([a, b, c, d]))
        }
        _ => None,
    }
}

/// 位置 `at` の文字の升の左上。
///
/// # 契約
/// - 拒む: [`Sheet::left_of`] の拒むものは `None`
/// - 後: 左の余白の右から文字の幅だけ右で、行ごとに [`CELL`] ずつ下 @test(sake::wizard wizmemo_matches_japanese_windows)
///
/// 篩型で絞らない: 位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Sheet, Field, usize) -> Option<Point>)]
fn spot(sheet: &Sheet, field: Field, at: usize) -> Option<Point> {
    let left = i32::try_from(field.margins & 0xFFFF).ok()?.checked_add(1)?;
    let line = i32::try_from(sheet.line_at(at)).ok()?;
    Some(Point { x: left.checked_add(sheet.left_of(at)?)?, y: line.checked_mul(CELL)?.checked_add(1)? })
}

/// 複数行の入力欄 `hwnd` (状態は `field`) のメッセージ。
///
/// # 契約
/// - 拒む: 測っていないメッセージ、何かある題名での作成、何も無い文字でない WM_SETTEXT、見えている間の WM_SIZE なら `End`
/// - 後: [`answer`] と [`placed`] の答え。WM_CREATE は棒の範囲を置いて 1、WM_SETFONT は書体と余白を替えて 1 (最後のエラーは [`super::dress`])、WM_SETTEXT は文字と選びと替えた印を無くして 1 で親に知らせない。EM_LIMITTEXT (0) と EM_SETMODIFY は状態を替えて 1、EM_REPLACESEL は [`insert`]、EM_SETSEL は [`select`]、EM_GETSEL は渡された番地にも書く。WM_NCHITTEST は [`hit`]、描画とフォーカスは [`super::super::ink`]。他の測ったメッセージは DefWindowProcA と同じ @test(sake::wizard wizmemo_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Field, [u32; 3]) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, field: Field, [message, wparam, lparam]: [u32; 3]) -> Result<Reply, End> {
    if let Some(value) = answer(field, message, wparam, lparam) {
        return Ok(Reply::Return(value));
    }
    let refused = unsupported(API, User32Case::UnmeasuredDerivedMessage);
    match message {
        WM_CREATE if ctx.dll().window(hwnd.0).is_some_and(|window| window.text.is_empty()) => {
            rewrite(ctx, hwnd, field, Wide::default())?;
            Ok(Reply::Return(TRUE))
        }
        WM_SIZE if !family::shown(ctx.dll(), hwnd) => Ok(Reply::Return(TRUE)),
        WM_SETFONT => super::dress(ctx, hwnd, field, wparam),
        WM_SETTEXT => {
            match super::super::super::control::messages::control_text(ctx, API, lparam)? {
                Ok(text) if text.is_empty() => rewrite(ctx, hwnd, Field { from: 0, selected: 0, modified: false, ..field }, Wide::default())?,
                Ok(_) => return Err(refused),
                Err(reply) => return Ok(reply),
            }
            Ok(Reply::Return(TRUE))
        }
        EM_LIMITTEXT if (wparam, lparam) == (0, 0) => {
            super::super::adopt(ctx, hwnd, Derived::Edit(Field { limit: NO_MEMO_LIMIT, ..field }))?;
            Ok(Reply::Return(TRUE))
        }
        EM_SETMODIFY if lparam == 0 => {
            super::super::adopt(ctx, hwnd, Derived::Edit(Field { modified: wparam != 0, ..field }))?;
            Ok(Reply::Return(TRUE))
        }
        EM_SETSEL => select(ctx, hwnd, field, wparam, lparam),
        EM_GETSEL => {
            for (at, value) in [(wparam, field.from), (lparam, field.selected)] {
                if at != 0
                    && let Err(reply) = ctx.write_or_raise(Va::new(at), &u32::from(value).to_le_bytes())?
                {
                    return Ok(reply);
                }
            }
            answer(field, EM_GETSEL, 0, 0).map(Reply::Return).ok_or(refused)
        }
        EM_REPLACESEL if wparam == 0 => insert(ctx, hwnd, field, lparam),
        EM_GETRECT => {
            let room = room(ctx.dll(), hwnd, field)?;
            super::answer_rect(ctx, lparam, room)
        }
        EM_GETLINECOUNT | EM_LINEINDEX | EM_LINELENGTH | EM_LINEFROMCHAR | EM_POSFROMCHAR if lparam == 0 => {
            let sheet = current(ctx, hwnd, field)?;
            placed(&sheet, field, message, wparam).map(Reply::Return).ok_or(refused)
        }
        WM_NCHITTEST => {
            let client = ctx.dll().window(hwnd.0).ok_or(state("当たりを尋ねる入力欄が無い"))?.client();
            hit(point(lparam), client).map(Reply::Return).ok_or(refused)
        }
        WM_NCPAINT if wparam == 1 => ink::frame(ctx, hwnd, field),
        WM_PAINT => ink::paint(ctx, hwnd, field),
        WM_SETFOCUS => ink::gain(ctx, hwnd, field),
        WM_KILLFOCUS => ink::lose(ctx, hwnd, field),
        WM_NCCALCSIZE | WM_IME_SETCONTEXT | WM_GETTEXT | WM_GETTEXTLENGTH | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED => def_window_proc_a(ctx, (hwnd, MessageNumber(message), Wparam(wparam), Lparam(lparam))),
        _ => Err(refused),
    }
}

/// 欄 `hwnd` の、挿入点の位置。
///
/// # 契約
/// - 拒む: 文字の無い欄と、一部だけの選びなら `End`
/// - 後: 選びの終わりの升の左上 @test(sake::wizard wizmemo_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 測る DC を作った後で止まる
pub(in crate::derived) fn caret(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, field: Field) -> Result<Point, End> {
    let sheet = current(ctx, hwnd, field)?;
    let at = usize::from(field.selected);
    let whole = field.from == 0 && at == sheet.letters.len();
    if sheet.letters.is_empty() || !(whole || field.from == field.selected) {
        return Err(unmeasured());
    }
    spot(&sheet, field, at).ok_or_else(unmeasured)
}

/// 親の面の `whole` にある欄 `hwnd` の、動かせない二つの棒の絵。
///
/// # 契約
/// - 拒む: 無いウィンドウは内部の不変条件の違反
/// - 後: [`bar::faded`] の並び @test(sake::wizard wizmemo_matches_japanese_windows)
pub(in crate::derived) fn bars(user: &User, hwnd: Hwnd, whole: Area) -> Result<Vec<Op>, End> {
    let (width, height) = user.window(hwnd.0).ok_or(state("棒を描く入力欄が無い"))?.client().size();
    Ok(bar::faded(Area::at(sake_geom::Point { x: whole.left.saturating_add(EDGE), y: whole.top.saturating_add(EDGE) }, Size { width: i64::from(width), height: i64::from(height) })))
}

/// 欄 `hwnd` の行と選びを DC `dc` に描く。
///
/// # 契約
/// - 拒む: [`sheet`] の拒むもの、フォーカスのある欄の一部だけの選びか、選びの中の何も無い行 (塗り方を測っていない) なら `End`
/// - 後: 地を DC の背景の色で塗り、行を上から描いた。フォーカスがあって選んでいれば、行の後ろは、行の終わりの 1 右まで COLOR_HIGHLIGHT @test(sake::wizard wizmemo_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
pub(in crate::derived) fn draw(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, field: Field, dc: Hgdi) -> Result<(), End> {
    let sheet = current(ctx, hwnd, field)?;
    let marked = field.active && field.marks();
    if marked && (field.from != 0 || usize::from(field.selected) != sheet.letters.len()) {
        return Err(unmeasured());
    }
    needs::select_font(ctx, dc, field.font);
    let back = ink::background(ctx, dc)?;
    let mut ops = vec![Op::Fill(seq::window_bounds(ctx, hwnd)?, back), Op::Within(area(room(ctx.dll(), hwnd, field)?))];
    for (number, line) in sheet.lines.iter().enumerate() {
        if line.count == 0 {
            if marked && number.saturating_add(1) != sheet.lines.len() {
                return Err(unmeasured());
            }
            continue;
        }
        let end = line.head.saturating_add(line.count);
        let (from, to) = spot(&sheet, field, line.head).zip(spot(&sheet, field, end)).ok_or_else(unmeasured)?;
        let (left, top) = (i64::from(from.x), i64::from(from.y));
        if marked {
            ops.push(Op::Fill(Area { left, top, right: i64::from(to.x).saturating_add(1), bottom: top.saturating_add(i64::from(CELL)) }, rgb(Color::Highlight)));
        }
        let text = sheet.letters.get(line.head..end).and_then(|letters| codepage::ansi(letters, ctx.core().code_page)).ok_or_else(unmeasured)?;
        ops.push(Op::Text((left, top), text, rgb(if marked { Color::HighlightText } else { Color::WindowText }), Smoothing::Font));
    }
    needs::draw_look(ctx, dc, &ops)
}

#[cfg(test)]
mod tests {
    use super::{Span, lines};

    /// CR LF ごとに行が終わり、終わりの CR LF の後には何も無い行がある。CR だけか LF だけの文字は断る。
    #[test]
    fn lines_end_at_every_pair() {
        let of = |text: &str| lines(&text.encode_utf16().collect::<Vec<_>>());
        assert_eq!(of(""), Some(vec![Span { head: 0, count: 0 }]));
        assert_eq!(of("ab\r\n\r\nc"), Some(vec![Span { head: 0, count: 2 }, Span { head: 4, count: 0 }, Span { head: 6, count: 1 }]));
        assert_eq!(of("ab\r\n"), Some(vec![Span { head: 0, count: 2 }, Span { head: 4, count: 0 }]));
        for refused in ["a\rb", "a\nb", "a\tb", "\n\r"] {
            assert_eq!(of(refused), None);
        }
    }
}

#[cfg(kani)]
mod proofs;
