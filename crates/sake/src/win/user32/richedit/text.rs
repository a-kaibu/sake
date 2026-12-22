//! RICHEDIT の文字: 末尾へ足す文字・書式・行の並び・絵・キャレット。体験版 206195984562 (WinRAR の自己解凍書庫) は、解凍の記録を
//! 末尾に一行ずつ足す。
//!
//! Windows 実機 (808、guest/sfxrich.ja-golden。見える RICHEDIT は CI の Windows Server 2025、guest/sfxpress.golden) で測ったこと:
//! - EM_SETSEL は選択の終わりの位置を UTF-16 の単位で返し、最後のエラーを、フォーカスがあれば ERROR_INVALID_HANDLE、無ければ
//!   ERROR_ACCESS_DENIED にする。
//! - EM_REPLACESEL は足したバイトの数を返し、最後のエラーを ERROR_INVALID_HANDLE にする。親へ知らせず、見えていても描くのは WM_PAINT。
//! - EM_GETCHARFORMAT は WM_SETFONT のフォントの書式 ([`format_bytes`])。太さを替えない EM_SETCHARFORMAT は 1 を返し、最後のエラーを
//!   ERROR_INVALID_HANDLE にする。
//! - 一行目の文字の左上は (1, 1)。行の高さは [`rows`]。CR と LF は、どちらも行の終わりの所にある。EM_LINEINDEX は無い行に -1。
//! - WM_PRINTCLIENT は何も描かずに 0。

use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::text::Wide;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdi32::Hgdi;
use crate::win::kernel32::codepage::ansi;
use crate::win::user32::wintext::title;
use crate::win::gdi32::look::{Op, Smoothing};
use crate::win::gdi32::surface::Area;
use crate::win::user32::control::{Control, Kind, paint};
use crate::win::user32::seq::{self, Done, Effect, Step};
use crate::win::user32::syscolor::{Color, rgb};
use crate::win::user32::{Hwnd, Role, User, needs};
use crate::win::{Reply, state};

/// 関数の名前 (扱わない使い方の報告)。
const API: &str = "ControlProc";
/// 行の終わり。
const BREAK: &[u8] = b"\r\n";
/// クライアントの左と上の余白。
const MARGIN: i64 = 1;
/// 足す文字の長さの上限 (それを超える文字は読まない)。
const TEXT_LIMIT: usize = 0x7FFF;
/// 1 画素の twip の数 (96 DPI)。
const TWIPS: u32 = 15;
/// CHARFORMATA の大きさ。
const FORMAT_SIZE: u32 = 60;
/// LOGFONTA の大きさ。
const LOGFONT_LEN: usize = 60;
/// LOGFONTA の文字の組の位置。
const CHARSET_AT: usize = 23;
/// LOGFONTA の書体の名前の位置。
const FACE_AT: usize = 28;
/// CHARFORMATA の dwMask の答え (CFM_BOLD・ITALIC・UNDERLINE・STRIKEOUT・PROTECTED・LINK・SIZE・COLOR・FACE・OFFSET・CHARSET)。
const WHOLE_MASK: u32 = 0xF800_003F;
/// CFE_AUTOCOLOR。
const AUTO_COLOR: u32 = 0x4000_0000;
/// CFM_BOLD と CFE_BOLD。
const BOLD: u32 = 1;
/// SCF_SELECTION。
const SCF_SELECTION: u32 = 1;
/// FW_NORMAL。
const NORMAL_WEIGHT: u32 = 400;
/// SHIFTJIS_CHARSET。
const SHIFTJIS: u8 = 128;

/// 行の置き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Rows {
    /// 行と行の間。
    pub height: i64,
    /// 行の上端から文字の上端まで。
    pub above: i64,
}

/// 文字の組 `charset`・文字の高さ `text` (tmHeight) の行の置き方。
///
/// # 契約
/// - 後: 日本語 (128) は、高さの 15 % (四捨五入) の余白を上と下に足す (guest/sfxrich.ja-golden: 12 で 16)。他は文字の高さのまま (guest/sfxpress.golden) @kani(user_rich_rows) @test(sake::guests richja::the_default_host_matches_windows) @test(sake::guests sfxpress::the_default_host_matches_windows)
///
/// 篩型で絞らない: 高さはどの値でも (飽和する)
#[must_use]
#[flux_rs::spec(fn(u8, i64) -> Rows)]
pub(super) const fn rows(charset: u8, text: i64) -> Rows {
    let above = if charset == SHIFTJIS { text.saturating_mul(15).saturating_add(50).wrapping_div(100) } else { 0 };
    Rows { height: text.saturating_add(above.saturating_mul(2)), above }
}

/// 高さ `height`・太さ `weight` と、斜体・下線・打ち消し線 `decorations` の文字の、CHARFORMATA の初めの六つの語。
///
/// # 契約
/// - 拒む: FW_NORMAL でない太さ、斜体・下線・打ち消し線 (Windows で測っていない)、twip が 32 ビットを超える高さは `None`
/// - 後: 大きさ、全ての欄の印、自動の色の印、twip の高さ、0 の持ち上げと色 (guest/sfxrich.ja-golden の format) @kani(user_rich_format) @test(sake::guests sfxpress::the_default_host_matches_windows)
///
/// 篩型で絞らない: 書体はどの値でも (測った形だけを通す)
#[must_use]
#[flux_rs::spec(fn(i32, u32, (u8, u8, u8)) -> Option<[u32; _]>)]
pub(super) const fn format_head(height: i32, weight: u32, decorations: (u8, u8, u8)) -> Option<[u32; 6]> {
    let (NORMAL_WEIGHT, (0, 0, 0)) = (weight, decorations) else { return None };
    match height.unsigned_abs().checked_mul(TWIPS) {
        Some(twips) => Some([FORMAT_SIZE, WHOLE_MASK, AUTO_COLOR, twips, 0, 0]),
        None => None,
    }
}

/// 論理フォント `logfont` (LOGFONTA) の文字の CHARFORMATA を、名前の終わりの 0 まで。
///
/// # 契約
/// - 拒む: [`format_head`] の拒む書体は `None`
/// - 後: [`format_head`] に、LOGFONTA の文字の組・幅の種類・名前を続けた並び。名前の終わりの 0 より後ろは無い (guest/sfxpress.golden の format.rest) @test(the_format_ends_at_the_end_of_the_face) @test(sake::guests sfxpress::the_default_host_matches_windows)
///
/// 篩型で絞らない: 書体はどの値でも (測った形だけを通す)
#[must_use]
#[flux_rs::spec(fn(&[u8; _]) -> Option<Vec<u8>>)]
fn format_bytes(logfont: &[u8; LOGFONT_LEN]) -> Option<Vec<u8>> {
    let word = |at: usize| logfont.get(at..at.checked_add(4)?)?.try_into().ok().map(u32::from_le_bytes);
    let [italic, underline, strike_out, charset] = word(20)?.to_le_bytes();
    let [_, _, _, pitch] = word(24)?.to_le_bytes();
    let head = format_head(word(0)?.cast_signed(), word(16)?, (italic, underline, strike_out))?;
    let mut bytes = Vec::new();
    for word in head {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&[charset, pitch]);
    for &byte in logfont.get(FACE_AT..)? {
        if byte == 0 {
            break;
        }
        bytes.push(byte);
    }
    bytes.push(0);
    Some(bytes)
}

/// 行: 始めのバイトの位置と、行の終わりを除いた文字。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Line {
    /// 始めのバイトの位置。
    start: usize,
    /// 文字。
    text: Vec<u8>,
}

/// 文字 `text` の行。
///
/// # 契約
/// - 後: CR LF で切った行。終わりが CR LF なら空の行で終わる @test(the_lines_end_at_the_breaks)
///
/// 篩型で絞らない: 文字はどの並びでも (切るだけ)
#[flux_rs::spec(fn(&[u8]) -> Vec<Line>)]
fn lines(text: &[u8]) -> Vec<Line> {
    let mut found = Vec::new();
    let mut start = 0usize;
    while let Some(rest) = text.get(start..) {
        let Some(len) = rest.windows(2).position(|pair| pair == BREAK) else {
            found.push(Line { start, text: rest.to_vec() });
            break;
        };
        found.push(Line { start, text: rest.iter().take(len).copied().collect() });
        start = start.saturating_add(len).saturating_add(BREAK.len());
    }
    found
}

/// 文字 `text` の、UTF-16 の単位の数と、文字の始めのバイトの位置 `at` の次の文字の始め。
///
/// # 契約
/// - 後: `at` が文字の途中なら次の文字の始め、始めならそのまま @test(the_characters_are_counted_by_their_lead_bytes)
///
/// 篩型で絞らない: 切れ端はどの長さでも (数えるだけ)
#[flux_rs::spec(fn(&[u8], CodePage, usize) -> (u32, usize))]
fn characters(text: &[u8], code_page: CodePage, at: usize) -> (u32, usize) {
    let (mut units, mut place, mut next) = (0u32, 0usize, None);
    while let Some(&byte) = text.get(place) {
        if place >= at && next.is_none() {
            next = Some(place);
        }
        let wide = code_page == CodePage::Japanese && crate::win::kernel32::codepage::cp932::is_lead(byte);
        place = place.saturating_add(if wide { 2 } else { 1 });
        units = units.saturating_add(1);
    }
    (units, next.unwrap_or(place))
}

/// RICHEDIT `hwnd` の文字と、空の文字の全体を選んでいるか。
///
/// # 契約
/// - 拒む: RICHEDIT でなければ内部の不変条件の違反、既定の ANSI コードページにできない文字なら `UnmeasuredRichEditMessage`
/// - 後: 既定の ANSI コードページの文字のバイトと、EM_SETSEL (0, -1) の後か
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ウィンドウの番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd) -> Result<(Vec<u8>, bool), End>)]
fn content(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(Vec<u8>, bool), End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("RICHEDIT が無い"))?;
    let whole = match &window.role {
        Role::Control(Control { kind: Kind::RichEdit { whole, .. }, .. }) => *whole,
        Role::Control(_) | Role::Guest | Role::Dialog(_) | Role::Screen => return Err(state("RICHEDIT でない")),
    };
    let text = ansi(window.text.units(), ctx.core().code_page).ok_or(unsupported(API, User32Case::UnmeasuredRichEditMessage))?;
    Ok((text, whole))
}

/// 選択が文字の終わりにある RICHEDIT `hwnd` の文字。
///
/// # 契約
/// - 拒む: 空の文字の全体を選んでいれば `UnmeasuredRichEditMessage`
/// - 後: 文字のバイトの写し
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ウィンドウの番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd) -> Result<Vec<u8>, End>)]
fn tail(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Vec<u8>, End> {
    let (text, whole) = content(ctx, hwnd)?;
    if whole { Err(unsupported(API, User32Case::UnmeasuredRichEditMessage)) } else { Ok(text) }
}

/// RICHEDIT `hwnd` に EM_SETSEL (0, -1) の印を付けるか外す。
///
/// # 契約
/// - 拒む: RICHEDIT でなければ内部の不変条件の違反
/// - 後: 印が `value` @test(sake::guests sfxpress::the_default_host_matches_windows)
/// - 変える: user.windows
/// - 失敗: 変えうる user.windows — 書き換えられる形で借りる。どのウィンドウも変えない
fn choose_whole(user: &mut User, hwnd: Hwnd, value: bool) -> Result<(), End> {
    let Some(Role::Control(Control { kind: Kind::RichEdit { whole, .. }, .. })) = user.windows.get_mut(&hwnd).map(|window| &mut window.role) else {
        return Err(state("RICHEDIT でない"));
    };
    *whole = value;
    Ok(())
}

/// EM_SETSEL (`from`, `to`)。
///
/// # 契約
/// - 拒む: 空の文字の全体 (0, -1) と、文字の終わりから後ろの空の選択の他 (Windows で測っていない) は `UnmeasuredRichEditMessage`
/// - 後: 選択の終わりの位置を UTF-16 の単位で返し、最後のエラーは、フォーカスがあれば ERROR_INVALID_HANDLE、無ければ ERROR_ACCESS_DENIED。空の文字の全体は、932 なら終わりの段落の印も数えて 2 @test(sake::guests sfxrich_matches_japanese_windows) @test(sake::guests sfxpress::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 選択を替えた後、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 位置はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn select(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, from: u32, to: u32) -> Result<Reply, End> {
    let code_page = ctx.core().code_page;
    let (text, _) = content(ctx, hwnd)?;
    let (units, _) = characters(&text, code_page, 0);
    let whole = text.is_empty() && from == 0 && to == u32::MAX;
    if !whole && (from != to || to < units || to > i32::MAX.cast_unsigned()) {
        return Err(unsupported(API, User32Case::UnmeasuredRichEditMessage));
    }
    choose_whole(ctx.dll_mut(), hwnd, whole)?;
    let end = match (whole, code_page) {
        (true, CodePage::Japanese) => 2,
        (true, CodePage::Western) => 0,
        (false, _) => units,
    };
    let focused = super::super::child::focused(ctx.dll(), hwnd);
    ctx.fail(if focused { WinError::INVALID_HANDLE } else { WinError::ACCESS_DENIED }, end)
}

/// EM_REPLACESEL: 文字の終わりに `addr` の文字を足す (`undo` は元に戻せるようにするか)。
///
/// # 契約
/// - 拒む: 元に戻せる足し方、NULL の文字、空の文字の全体を選んだ所へ空でない文字を足すこと、CR LF でない CR か LF、上限を超える長さは `UnmeasuredRichEditMessage`
/// - 後: 足したバイトの数を返し、最後のエラーは ERROR_INVALID_HANDLE。選択は文字の終わり。見えていれば後の WM_PAINT で描く @test(sake::guests sfxrich_matches_japanese_windows) @test(sake::guests sfxpress::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字を足した後、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn append(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, undo: u32, addr: u32) -> Result<Reply, End> {
    let unmeasured = || unsupported(API, User32Case::UnmeasuredRichEditMessage);
    if undo != 0 || addr == 0 {
        return Err(unmeasured());
    }
    let at = ctx.at();
    let added = match abi::read_name(ctx.core().process, ctx.env(), Va::new(addr), TEXT_LIMIT, unmeasured()).or_raise(at)? {
        Ok(added) => added,
        Err(reply) => return Ok(reply),
    };
    let (text, whole) = content(ctx, hwnd)?;
    let Kind::RichEdit { limit, .. } = paint::control(ctx.dll(), hwnd)?.1.kind else { return Err(state("RICHEDIT でない")) };
    let long = text.len().saturating_add(added.len()) > crate::guest::host_len(limit);
    let torn = lines(&added).iter().any(|line| line.text.iter().any(|byte| BREAK.contains(byte)));
    if torn || long || (whole && !added.is_empty()) {
        return Err(unmeasured());
    }
    choose_whole(ctx.dll_mut(), hwnd, false)?;
    let wide = title(ctx, &added)?;
    let window = ctx.dll_mut().windows.get_mut(&hwnd).ok_or(state("RICHEDIT が無い"))?;
    window.text = Wide::new([window.text.units(), wide.units()].concat());
    let shown = super::super::family::shown(ctx.dll(), hwnd);
    let steps = if shown && !added.is_empty() { vec![Step::Effect(Effect::Invalidate(hwnd))] } else { Vec::new() };
    ctx.set_last_error(WinError::INVALID_HANDLE)?;
    let count = u32::try_from(added.len()).map_err(|_| state("足した文字の長さが 32 ビットを超えた"))?;
    seq::run(ctx, at.thread, steps, Done::Value(count))
}

/// EM_GETSEL: 選択の始めと終わり (バイトの位置) を `out` の二つの番地へ書く。
///
/// # 契約
/// - 拒む: 空の文字の全体を選んでいるか、0xFFFF より後ろの位置 (Windows で測っていない) なら `UnmeasuredRichEditMessage`
/// - 後: 文字の終わりの位置を書き、始めを下位・終わりを上位の語に持つ値 @test(sake::guests sfxrich_matches_japanese_windows) @test(sake::guests richja::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 片方を書いた後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリへ書くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn selected(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, out: (u32, u32)) -> Result<Reply, End> {
    let end = u16::try_from(tail(ctx, hwnd)?.len()).map(u32::from).map_err(|_| unsupported(API, User32Case::UnmeasuredRichEditMessage))?;
    for addr in [out.0, out.1] {
        if addr != 0 && let Err(reply) = ctx.write_or_raise(Va::new(addr), &end.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(end << 16 | end))
}

/// EM_GETCHARFORMAT: 選択の書式を `out` の CHARFORMATA へ書く。
///
/// # 契約
/// - 拒む: 空の文字の全体を選んでいるか、CHARFORMATA でない cbSize、[`format_bytes`] の拒む書式なら `UnmeasuredRichEditMessage`
/// - 後: 書式を名前の終わりの 0 まで書いて有効な欄の印を返し、最後のエラーは変えない @test(sake::guests sfxrich_matches_japanese_windows) @test(sake::guests sfxpress::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn format(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, out: u32) -> Result<Reply, End> {
    let unmeasured = || unsupported(API, User32Case::UnmeasuredRichEditMessage);
    tail(ctx, hwnd)?;
    let at = ctx.at();
    let [size] = match abi::read_value::<[u32; 1]>(ctx.core().process, ctx.env(), Va::new(out)).or_raise(at)? {
        Ok(size) => size,
        Err(reply) => return Ok(reply),
    };
    if size != FORMAT_SIZE {
        return Err(unmeasured());
    }
    let bytes = format_bytes(&logfont(ctx, hwnd)?).ok_or_else(unmeasured)?;
    if let Err(reply) = ctx.write_or_raise(Va::new(out), &bytes)? {
        return Ok(reply);
    }
    Ok(Reply::Return(WHOLE_MASK))
}

/// EM_SETCHARFORMAT: 範囲 `range` の書式を `addr` の CHARFORMATA にする。
///
/// # 契約
/// - 拒む: 選択 (SCF_SELECTION) の太さだけを、今と同じ太くないものにするのでなければ (Windows で測っていない) `UnmeasuredRichEditMessage`
/// - 後: 1 を返し、最後のエラーは ERROR_INVALID_HANDLE @test(sake::guests sfxrich_matches_japanese_windows) @test(sake::guests sfxpress::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn set_format(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, range: u32, addr: u32) -> Result<Reply, End> {
    tail(ctx, hwnd)?;
    let at = ctx.at();
    let [size, mask, effects] = match abi::read_value::<[u32; 3]>(ctx.core().process, ctx.env(), Va::new(addr)).or_raise(at)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if range != SCF_SELECTION || size != FORMAT_SIZE || mask != BOLD || effects & BOLD != 0 {
        return Err(unsupported(API, User32Case::UnmeasuredRichEditMessage));
    }
    ctx.fail(WinError::INVALID_HANDLE, 1)
}

/// RICHEDIT `hwnd` の書体の LOGFONTA。
///
/// # 契約
/// - 拒む: 消したフォントなら `UnmeasuredRichEditMessage`、RICHEDIT でなければ内部の不変条件の違反
/// - 後: WM_SETFONT のフォント (無ければ System) @test(sake::guests sfxrich_matches_japanese_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ウィンドウの番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd) -> Result<[u8; _], End>)]
fn logfont(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<[u8; LOGFONT_LEN], End> {
    let font = Hgdi(paint::control(ctx.dll(), hwnd)?.1.font);
    needs::logfont(ctx, font).ok_or(unsupported(API, User32Case::UnmeasuredRichEditMessage))
}

/// 並べた行。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    /// 行。
    line: Line,
    /// 文字の幅。
    wide: i64,
    /// 行の上端 (クライアントの座標)。
    top: i64,
}

/// 行を並べた RICHEDIT。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Page {
    /// 上からの行。
    placed: Vec<Row>,
    /// 行の置き方。
    rows: Rows,
}

/// RICHEDIT `hwnd` の行を、フォントを選んだ DC `dc` の寸法で並べる。
///
/// # 契約
/// - 拒む: 空の文字の全体を選んでいるか、寸法を引けなければ `End`、幅か高さに収まらない (折り返すか巻く) 行は `RichEditTextFlows`
/// - 後: 上の余白から行の高さごとに並べた行と、置き方 @test(sake::guests sfxrich_matches_japanese_windows)
/// - 失敗: 何も変えない
fn page(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, dc: Hgdi) -> Result<Page, End> {
    let text = tail(ctx, hwnd)?;
    let (width, height) = ctx.dll().window(hwnd.0).ok_or(state("RICHEDIT が無い"))?.client.size();
    let charset = *logfont(ctx, hwnd)?.get(CHARSET_AT).ok_or(state("LOGFONTA の文字の組"))?;
    let rows = rows(charset, needs::text_size(ctx, dc, b"")?.height);
    let mut placed = Vec::new();
    let mut top = MARGIN;
    for line in lines(&text) {
        let wide = needs::text_size(ctx, dc, &line.text)?.width;
        if wide.saturating_add(MARGIN.saturating_mul(2)) > i64::from(width) {
            return Err(unsupported(API, User32Case::RichEditTextFlows));
        }
        placed.push(Row { line, wide, top });
        top = top.saturating_add(rows.height);
    }
    if top > i64::from(height) {
        return Err(unsupported(API, User32Case::RichEditTextFlows));
    }
    Ok(Page { placed, rows })
}

/// RICHEDIT `hwnd` の行を並べ、並べた DC と一緒に `work` へ渡す。
///
/// # 契約
/// - 拒む: DC を作れないか [`page`] か `work` の拒むものなら `End`
/// - 後: `work` の答え。DC は消した
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
fn with_page<T>(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, work: impl FnOnce(&mut Ctx<'_, '_, User>, Hgdi, Page) -> Result<T, End>) -> Result<T, End> {
    let dc = paint::control_dc(ctx, hwnd, false)?;
    let page = page(ctx, hwnd, dc)?;
    let answer = work(ctx, dc, page)?;
    needs::discard_dc(ctx, dc);
    Ok(answer)
}

/// EM_GETLINECOUNT。
///
/// # 契約
/// - 拒む: [`page`] の拒むもの
/// - 後: 行の数 @test(sake::guests sfxrich_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
pub(super) fn line_count(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let count = with_page(ctx, hwnd, |_, _, page| Ok(page.placed.len()))?;
    Ok(Reply::Return(u32::try_from(count).map_err(|_| state("行の数が 32 ビットを超えた"))?))
}

/// EM_LINEINDEX: 番号 `line` の行の始めのバイトの位置。
///
/// # 契約
/// - 拒む: [`page`] の拒むもの、キャレットの行を問う -1 (Windows で測っていない)
/// - 後: 行の始め。無い行は -1 @test(sake::guests sfxrich_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
///
/// 篩型で絞らない: 行の番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn line_index(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, line: u32) -> Result<Reply, End> {
    if line == u32::MAX {
        return Err(unsupported(API, User32Case::UnmeasuredRichEditMessage));
    }
    let start = with_page(ctx, hwnd, |_, _, page| Ok(page.placed.get(crate::guest::host_len(line)).map(|row| row.line.start)))?;
    let Some(start) = start else { return Ok(Reply::Return(u32::MAX)) };
    Ok(Reply::Return(u32::try_from(start).map_err(|_| state("行の始めが 32 ビットを超えた"))?))
}

/// EM_GETFIRSTVISIBLELINE。
///
/// # 契約
/// - 拒む: [`page`] の拒むもの (巻くものを含む)
/// - 後: 巻いていないので 0 @test(sake::guests sfxrich_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
pub(super) fn first_line(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    with_page(ctx, hwnd, |_, _, _| Ok(Reply::Return(0)))
}

/// EM_POSFROMCHAR: バイトの位置 `index` の文字の左上を `out` の POINT へ書く。
///
/// # 契約
/// - 拒む: [`page`] の拒むもの、文字の終わりより後ろの位置 (Windows で測っていない)
/// - 後: クライアントの座標を書いて 0。二バイトの文字の途中は次の文字の所 @test(sake::guests sfxrich_matches_japanese_windows) @test(sake::guests richja::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
///
/// 篩型で絞らない: 番地と位置はどの値でも (ゲストのメモリへ書くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn position(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, out: u32, index: u32) -> Result<Reply, End> {
    let code_page = ctx.core().code_page;
    let index = crate::guest::host_len(index);
    if index > content(ctx, hwnd)?.0.len() {
        return Err(unsupported(API, User32Case::UnmeasuredRichEditMessage));
    }
    let (x, y) = with_page(ctx, hwnd, |ctx, dc, page| {
        let Row { line, top, .. } = page.placed.iter().rfind(|row| row.line.start <= index).ok_or(state("位置の行が無い"))?;
        let (_, end) = characters(&line.text, code_page, index.saturating_sub(line.start));
        let before = line.text.get(..end).ok_or(state("位置が行の外"))?;
        Ok((MARGIN.saturating_add(needs::text_size(ctx, dc, before)?.width), *top))
    })?;
    let side = |side: i64| i32::try_from(side).map(i32::to_le_bytes).map_err(|_| state("文字の位置が 32 ビットを超えた"));
    if let Err(reply) = ctx.write_or_raise(Va::new(out), &[side(x)?, side(y)?].concat())? {
        return Ok(reply);
    }
    Ok(Reply::Return(0))
}

/// RICHEDIT `hwnd` のクライアントを描く。
///
/// # 契約
/// - 拒む: [`page`] の拒むもの、描けなければ `End`
/// - 後: COLOR_WINDOW の上に COLOR_WINDOWTEXT の行 @test(sake::guests sfxpress::the_default_host_matches_windows) @test(sake::guests richja::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
pub(in crate::win::user32) fn paint(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(), End> {
    let whole = seq::window_bounds(ctx, hwnd)?;
    with_page(ctx, hwnd, |ctx, dc, page| {
        let mut ops = vec![Op::Fill(whole, rgb(Color::Window))];
        for row in page.placed.iter().filter(|row| !row.line.text.is_empty()) {
            ops.push(Op::Text((MARGIN, row.top.saturating_add(page.rows.above)), row.line.text.clone(), rgb(Color::WindowText), Smoothing::Font));
        }
        needs::draw_look(ctx, dc, &ops)
    })
}

/// RICHEDIT `hwnd` の文字の終わりのキャレット。
///
/// # 契約
/// - 拒む: [`page`] の拒むもの
/// - 後: 最後の行の文字の右の、幅 1・行の高さの矩形 @test(sake::guests sfxpress::the_default_host_matches_windows) @test(sake::guests richja::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
pub(in crate::win::user32) fn caret_area(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Area, End> {
    with_page(ctx, hwnd, |_, _, page| {
        let row = page.placed.last().ok_or(state("RICHEDIT の行が無い"))?;
        let left = MARGIN.saturating_add(row.wide);
        Ok(Area { left, top: row.top, right: left.saturating_add(1), bottom: row.top.saturating_add(page.rows.height) })
    })
}

#[cfg(test)]
mod tests {
    use super::{CodePage, LOGFONT_LEN, Line, characters, format_bytes, lines};

    /// CR LF で切り、終わりの CR LF の後ろは空の行。
    #[test]
    fn the_lines_end_at_the_breaks() {
        let line = |start, text: &[u8]| Line { start, text: text.to_vec() };
        assert_eq!(lines(b""), vec![line(0, b"")]);
        assert_eq!(lines(b"ab"), vec![line(0, b"ab")]);
        assert_eq!(lines(b"ab\r\n"), vec![line(0, b"ab"), line(4, b"")]);
        assert_eq!(lines(b"\r\n\r\nc"), vec![line(0, b""), line(2, b""), line(4, b"c")]);
    }

    /// 932 の二バイトの文字は一つに数え、途中の位置は次の文字の始めになる。1252 はバイトごと。
    #[test]
    fn the_characters_are_counted_by_their_lead_bytes() {
        let text = b"\x82\xA0a\x82\xA2";
        assert_eq!([0, 1, 2, 3, 4, 5].map(|at| characters(text, CodePage::Japanese, at)), [(3, 0), (3, 2), (3, 2), (3, 3), (3, 5), (3, 5)]);
        assert_eq!([0, 1, 4, 5].map(|at| characters(text, CodePage::Western, at)), [(5, 0), (5, 1), (5, 4), (5, 5)]);
    }

    /// 書式は 26 バイトの頭の後に名前と終わりの 0 が続き、そこで終わる。太い書体の書式は無い。
    #[test]
    fn the_format_ends_at_the_end_of_the_face() {
        let logfont = |weight: u8| -> [u8; LOGFONT_LEN] {
            core::array::from_fn(|at| match at {
                0 => 12,
                16 => weight,
                17 => 1,
                23 => 128,
                27 => 0x32,
                28 => b'M',
                29 => b'S',
                31 => b'x',
                _ => 0,
            })
        };
        let head = [60, 0, 0, 0, 0x3F, 0, 0, 0xF8, 0, 0, 0, 0x40, 180, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 128, 0x32];
        assert_eq!(format_bytes(&logfont(0x90)), Some([&head[..], b"MS\0"].concat()));
        assert_eq!(format_bytes(&logfont(0xBC)), None);
    }
}
