//! 字の並びの大きさを測る DrawTextW (user32)。Delphi のフォームがラベルとボタンの名前の大きさを測る呼び方。
//!
//! 808 の日本語版 Windows (guest/drawcalc.ja-golden・guest/wiztext.ja-golden・guest/wizfont.ja-golden) で測った規則
//! (旗 0x540 = DT_CALCRECT | DT_NOCLIP | DT_EXPANDTABS と、それに DT_NOPREFIX を足した 0xD40):
//! - 行は CR・LF・CR LF・LF CR で終わる。答えと長方形の高さは行の数 × tmHeight、幅は一番長い行の幅で、左と上は渡した長方形のまま。
//!   終わりの行の後ろの空の行も数える。
//! - タブは行の頭から tmAveCharWidth の 8 倍の、今より右の次の位置まで進む。
//! - DT_NOPREFIX の無い旗では `&` は次の文字の下線の印で幅が無く、`&&` は一つの `&`。
//! - 長さ 0 は 1 を返して長方形を変えない。長さ -1 の空の文字列は 1 を返して幅と高さを 0 にする。
//! - 行の終わりの他の文字があれば最後のエラーは 0 になり、無ければ変わらない。
//! - DT_WORDBREAK を足した 0x550 と 0xD50 は長方形の幅で折り返す (`sake_user32_core::drawtext::wrap`)。幅が正でなければ 1 を返して長方形と最後のエラーを変えない。

use sake_geom::{Point, Size};
use sake_user32_core::extents::{box_at, lines_height, row_bottom, wide_bytes, width_between};
use sake_user32_core::drawtext::{Advance, Measured, Measuring, Piece, Refusal, TabStep, Tabs, pieces, wrap};
use sake_user32_core::drawtext::kerns::{Kerns, kerning_runs};
use self::caption::draw_text_a;
use sake_winapi::encoding::Encoding;
use super::User;
use super::needs::{self, text_cell, text_letter};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake_gdi32::Hgdi;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, read_rect_16, unsupported};
use sake::win::args::{DataLength, Flags, Hdc};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;

/// 字の並びの関数。
pub static APIS: [Api; 2] = [row!(User32, "DrawTextW", portable draw_text_w), row!(User32, "DrawTextA", draw_text_a)];

/// 関数の名前。
const API: &str = "DrawTextW";
/// DT_CALCRECT | DT_EXPANDTABS。
const CALCULATE: u32 = 0x400;
/// DT_EXPANDTABS。
const EXPAND_TABS: u32 = 0x40;
/// DT_NOCLIP。大きさを測るときは何も変えない (guest/drawtextex.golden)。
const NO_CLIP: u32 = 0x100;
/// DT_WORDBREAK。
const WORD_BREAK: u32 = 0x10;
/// DT_NOPREFIX。
const NO_PREFIX: u32 = 0x800;
/// 読む文字の数の上限。
const TEXT_LIMIT: u32 = 0x1_0000;

/// 並び `text` の文字ごとの、次の字との詰め幅 ([`sake_gdi32::text::extent::kerns`])。行の終わりとタブをまたいでは詰めない。
///
/// # 契約
/// - 拒む: gdi32 の拒むもの
/// - 後: 文字の順の詰め幅 @test(sake::guests kernpair::the_default_host_matches_windows) @test(sake::guests kernmore::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, &str, u32, &[u16], bool) -> Result<Kerns, End>)]
pub(crate) fn kerns(ctx: &Ctx<'_, '_, User>, api: &'static str, dc: u32, text: &[u16], marks: bool) -> Result<Kerns, End> {
    let mut found = Vec::new();
    for run in kerning_runs(pieces(text, marks)) {
        found.extend(sake_gdi32::text::extent::kerns(ctx.under(), api, dc, &run)?);
    }
    Ok(Kerns::new(found))
}

/// DrawTextA の `&` を印にしないバイトの並び `bytes` の、[`kerns`] の詰め幅。
///
/// # 契約
/// - 拒む: コードページで文字にできない並びと、[`kerns`] の拒むもの
/// - 後: [`kerns`] の答え @test(sake::guests msgbox::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, &str, u32, &[u8]) -> Result<Kerns, End>)]
pub(crate) fn kerns_of(ctx: &Ctx<'_, '_, User>, api: &'static str, dc: u32, bytes: &[u8]) -> Result<Kerns, End> {
    let units = sake::win::kernel32::codepage::wide(bytes, ctx.core().code_page).ok_or(unsupported(api, User32Case::UnreadableDrawText))?;
    kerns(ctx, api, dc, &units, false)
}

/// 並び `text` を測る。
///
/// # 契約
/// - 拒む: DC でないか測っていない書体、測っていない文字、32 ビットに収まらない大きさ
/// - 後: 行の数 × tmHeight と一番長い行の幅 @test(sake::guests japan::drawcalc::the_japanese_host_matches_windows) @test(sake::guests japan::wiztext::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, u32, &[u16], (bool, Tabs), TabStep) -> Result<Measured, End>)]
fn measure(ctx: &Ctx<'_, '_, User>, dc: u32, text: &[u16], (marks, tabs): (bool, Tabs), step: TabStep) -> Result<Measured, End> {
    let (line, _) = text_cell(ctx, API, dc)?;
    let too_wide = || refused(API, Refusal::TooLong);
    let mut found = Measuring::new(line, step);
    let mut kerns = kerns(ctx, API, dc, text, marks)?;
    for next in pieces(text, marks) {
        let next = match next {
            Piece::Break => Advance::Break,
            Piece::Tab => tabs.advance(),
            Piece::Mark => Advance::Mark,
            Piece::Letter(letter) => Advance::Letter(kerns.widened(text_letter(ctx, API, dc, letter)?)),
        };
        found.put(next).ok_or_else(too_wide)?;
    }
    Ok(found.found())
}

/// 並び `text` の、折り返しから見た一つ分ずつ (& の印は除く)。
///
/// # 契約
/// - 拒む: DC でないか測っていない書体、測っていない文字
/// - 後: 行の終わり・タブ・幅と種類のある文字の並び @test(sake::guests japan::wraptext::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, u32, &[u16], (bool, Tabs)) -> Result<Vec<wrap::Glyph>, End>)]
fn glyphs(ctx: &Ctx<'_, '_, User>, dc: u32, text: &[u16], (marks, tabs): (bool, Tabs)) -> Result<Vec<wrap::Glyph>, End> {
    let mut glyphs = Vec::with_capacity(text.len());
    let mut kerns = kerns(ctx, API, dc, text, marks)?;
    for next in pieces(text, marks) {
        match next {
            Piece::Break => glyphs.push(wrap::Glyph::Break),
            Piece::Tab => glyphs.push(tabs.glyph()),
            Piece::Mark => {}
            Piece::Letter(letter) => {
                let width = kerns.widened(text_letter(ctx, API, dc, letter)?);
                glyphs.push(wrap::Glyph::Letter(width, wrap::class_of(letter).map_err(|why| refused(API, why))?));
            }
        }
    }
    Ok(glyphs)
}

/// 描く行一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Row {
    /// 行の上端。
    pub top: i64,
    /// 行の初めの、並びの中の一つ分の番号。
    pub head: usize,
    /// 行の文字。
    pub text: Vec<u16>,
}

/// 並び `text` を DC の書体で幅 `width` で折り返した、上から順の行 (& は印にしない)。
///
/// # 契約
/// - 拒む: DC でないか測っていない書体、測っていない文字、タブのある並び、[`wrap::rows`] の拒むもの
/// - 後: 行ごとの文字と、行の番号 × tmHeight の上端。折り返した所の空白は消える @test(sake::guests japan::wizpaint::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, Hgdi, &[u16], i32) -> Result<Vec<Row>, End>)]
pub(crate) fn wrapped_rows(ctx: &Ctx<'_, '_, User>, dc: Hgdi, text: &[u16], width: i32) -> Result<Vec<Row>, End> {
    let (line, average) = text_cell(ctx, API, dc.0)?;
    let glyphs = glyphs(ctx, dc.0, text, (false, Tabs::Expanded))?;
    // 一つ分ずつの文字。行の終わり (CR LF) は二文字で一つ分。
    let mut letters = Vec::with_capacity(glyphs.len());
    for next in pieces(text, false) {
        letters.push(match next {
            Piece::Tab => return Err(unsupported(API, User32Case::TabInWrappedRow)),
            Piece::Letter(letter) => Some(letter),
            Piece::Break | Piece::Mark => None,
        });
    }
    let (mut rows, mut top) = (Vec::new(), 0i64);
    let step = TabStep::of(average).ok_or_else(|| refused(API, Refusal::TooLong))?;
    wrap::rows(&glyphs, width, step, |head, count, _| {
        let text = letters.iter().skip(head).take(count).copied().flatten().collect();
        rows.push(Row { top, head, text });
        top = row_bottom(top, line.cast_unsigned());
        Ok(())
    }).map_err(|why| refused(API, why))?;
    Ok(rows)
}

/// 並び `text` を幅 `width` で折り返して測る ([`wrap::wrapped`])。
///
/// # 契約
/// - 拒む: DC でないか測っていない書体、測っていない文字、[`wrap::wrapped`] の拒むもの
/// - 後: 折り返した行の数 × tmHeight と一番長い行の幅 @test(sake::guests japan::wraptext::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, u32, &[u16], (bool, Tabs), (i32, TabStep)) -> Result<Measured, End>)]
fn measure_wrapped(ctx: &Ctx<'_, '_, User>, dc: u32, text: &[u16], reading: (bool, Tabs), (width, step): (i32, TabStep)) -> Result<Measured, End> {
    let too_wide = || refused(API, Refusal::TooLong);
    let (line, _) = text_cell(ctx, API, dc)?;
    let glyphs = glyphs(ctx, dc, text, reading)?;
    let found = wrap::wrapped(&glyphs, width, step).map_err(|why| refused(API, why))?;
    let height = lines_height(line, found.lines).ok_or_else(too_wide)?;
    Ok(Measured { width: found.width, height, drawn: glyphs.iter().any(|glyph| *glyph != wrap::Glyph::Break) })
}

/// 文字列の引数 `text` と長さ `count` の並び。
///
/// # 契約
/// - 拒む: -1 でない負の長さか [`TEXT_LIMIT`] を超える長さは DrawTextTooLong、読めなければ UnreadableDrawText
/// - 後: 長さが -1 なら 0 の前まで、他は長さの分の文字 @test(sake::guests japan::drawcalc::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32) -> Result<Vec<u16>, End>)]
fn read_text(ctx: &mut Ctx<'_, '_, User>, text: u32, count: u32) -> Result<Vec<u16>, End> {
    let process = ctx.core().process;
    let limit = if count == u32::MAX { TEXT_LIMIT } else { count };
    if limit > TEXT_LIMIT {
        return Err(unsupported(API, User32Case::DrawTextTooLong));
    }
    let limit = usize::try_from(limit).map_err(|_| unsupported(API, User32Case::DrawTextTooLong))?;
    if count == u32::MAX {
        let found = abi::read_wide(process, ctx.env(), Va::new(text), limit).or_unsupported(API, User32Case::UnreadableDrawText)?;
        return found.map(|text| text.units().to_vec()).ok_or(unsupported(API, User32Case::DrawTextTooLong));
    }
    let bytes = abi::read_vec(process, ctx.env(), Va::new(text), wide_bytes(limit)).or_unsupported(API, User32Case::UnreadableDrawText)?;
    let mut units = Vec::with_capacity(limit);
    for &pair in bytes.as_chunks::<2>().0 {
        units.push(u16::from_le_bytes(pair));
    }
    Ok(units)
}

/// `DrawTextW(DC, 文字列, 長さ, 長方形, 旗)`。大きさだけを測る旗。
///
/// # 契約
/// - 後: [`calculate`] @test(sake::guests japan::drawcalc::the_japanese_host_matches_windows) @test(sake::guests japan::wiztext::the_japanese_host_matches_windows) @test(sake::guests japan::wizfont::the_japanese_host_matches_windows) @test(sake::guests japan::wraptext::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hdc, Va, DataLength, Va, Flags)) -> Result<Reply, End>)]
fn draw_text_w(ctx: &mut Ctx<'_, '_, User>, args: (Hdc, Va, DataLength, Va, Flags)) -> Result<Reply, End> {
    calculate(ctx, Encoding::Wide, args)
}

/// 大きさを測る旗か。
///
/// # 契約
/// - 後: DT_CALCRECT と DT_EXPANDTABS に DT_NOCLIP・DT_NOPREFIX・DT_WORDBREAK を足したものの他の旗が無ければ真 @test(sake::guests wrapa::the_default_host_matches_windows)
#[flux_rs::spec(fn(u32) -> bool)]
const fn measuring(flags: u32) -> bool {
    flags & !(NO_PREFIX | WORD_BREAK | NO_CLIP | EXPAND_TABS) == CALCULATE
}

/// 大きさだけを測る旗の DrawTextW と DrawTextA。
///
/// # 契約
/// - 拒む: [`measuring`] でない旗、[`ex::units`] と [`measure`] と [`measure_wrapped`] の拒むもの、折り返す長さ -1 の空の文字列、読めないか書けない長方形
/// - 後: 高さ (空なら 1) を返し、長方形の右と下を左と上に大きさを足した所にする。長さ 0 なら DrawTextW は 1、DrawTextA は 0、折り返す幅が正でなければ 1 を返して長方形は変えない @test(sake::guests japan::drawcalc::the_japanese_host_matches_windows) @test(sake::guests wrapa::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, (Hdc, Va, DataLength, Va, Flags)) -> Result<Reply, End>)]
fn calculate(ctx: &mut Ctx<'_, '_, User>, width: Encoding, (dc, text, count, rect, flags): (Hdc, Va, DataLength, Va, Flags)) -> Result<Reply, End> {
    let (dc, text, count, rect, flags) = (dc.0, text.get(), count.0, rect.get(), flags.0);
    if !measuring(flags) {
        return Err(unsupported(API, User32Case::UnmeasuredDrawTextFlags));
    }
    if count == 0 {
        text_cell(ctx, API, dc)?;
        return Ok(Reply::Return(u32::from(width == Encoding::Wide)));
    }
    let at = ctx.at();
    let Ok([left, top, limit, _]) = read_rect_16(ctx.core().process, ctx.env(), at, rect)? else { return Err(unsupported(API, User32Case::UnreadableRect)) };
    let room = (flags & WORD_BREAK != 0).then(|| width_between(Point { x: left, y: limit }).ok_or(unsupported(API, User32Case::DrawTextTooLong))).transpose()?;
    if room.is_some_and(|room| room <= 0) {
        text_cell(ctx, API, dc)?;
        return Ok(Reply::Return(1));
    }
    let units = ex::units(ctx, width, text, count)?;
    if room.is_some() && units.is_empty() {
        return Err(unsupported(API, User32Case::UnmeasuredDrawTextFlags));
    }
    settle(ctx, (dc, rect), (left, top), (&units, (flags & NO_PREFIX == 0, Tabs::of(flags))), room)
}

/// 並び `units` (`marks` なら & は印) を、`room` があればその幅で折り返して測り、長方形 `rect` に書く。
///
/// # 契約
/// - 拒む: [`measure`] と [`measure_wrapped`] の拒むもの、書けない長方形
/// - 後: 高さ (空なら 1) を返し、長方形の右と下を `left` と `top` に大きさを足した所にする。行の終わりの他の文字があれば最後のエラーは 0 @test(sake::guests japan::drawcalc::the_japanese_host_matches_windows) @test(sake::guests japan::wraptext::the_japanese_host_matches_windows) @test(sake::guests japan::wizlist::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32), (i32, i32), (&[u16], (bool, Tabs)), Option<i32>) -> Result<Reply, End>)]
fn settle(ctx: &mut Ctx<'_, '_, User>, (dc, rect): (u32, u32), (left, top): (i32, i32), (units, reading): (&[u16], (bool, Tabs)), room: Option<i32>) -> Result<Reply, End> {
    let (_, average) = text_cell(ctx, API, dc)?;
    let step = TabStep::of(average).ok_or_else(|| refused(API, Refusal::TooLong))?;
    let mut found = match room {
        Some(room) => measure_wrapped(ctx, dc, units, reading, (room, step))?,
        None => measure(ctx, dc, units, reading, step)?,
    };
    let answer = if units.is_empty() { 1 } else { found.height };
    if units.is_empty() {
        found.height = 0;
    }
    let size = Size { width: found.width, height: found.height };
    let bytes = box_at(Point { x: left, y: top }, size).ok_or(unsupported(API, User32Case::DrawTextTooLong))?.bytes();
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(rect), &bytes).or_unsupported(API, User32Case::UnwritableRect)?;
    if found.drawn {
        needs::text_measured(ctx)?;
    }
    Ok(Reply::Return(answer.cast_unsigned()))
}

mod caption;
pub(crate) mod ex;
pub(crate) use caption::{lines as laid_lines, picture as laid_picture};
mod label;
mod row;
mod wrapped;

/// 計算が断る理由の場合。
fn refused(api: &'static str, why: Refusal) -> End {
    unsupported(api, match why {
        Refusal::TooLong => User32Case::DrawTextTooLong,
        Refusal::UnmeasuredMark => User32Case::UnmeasuredDrawTextMark,
        Refusal::UnmeasuredWrapLetter => User32Case::UnmeasuredWrapLetter,
        Refusal::UnmeasuredWrapBlank => User32Case::UnmeasuredWrapBlank,
    })
}
