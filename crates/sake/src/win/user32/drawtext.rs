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
//! - DT_WORDBREAK を足した 0x550 と 0xD50 は長方形の幅で折り返す ([`wrap`])。幅が正でなければ 1 を返して長方形と最後のエラーを変えない。

use self::caption::draw_text_a;
use super::User;
use super::needs::{text_cell, text_letter};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::gdi32::Hgdi;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, read_rect_16, unsupported};
use crate::win::args::{DataLength, Flags, Hdc};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

/// 字の並びの関数。
pub static APIS: [Api; 2] = [api!(User32, "DrawTextW", draw_text_w), api!(User32, "DrawTextA", draw_text_a)];

/// 関数の名前。
const API: &str = "DrawTextW";
/// DT_CALCRECT | DT_NOCLIP | DT_EXPANDTABS。
const MEASURE: u32 = 0x540;
/// DT_WORDBREAK。
const WORD_BREAK: u32 = 0x10;
/// DT_NOPREFIX。
const NO_PREFIX: u32 = 0x800;
/// 読む文字の数の上限。
const TEXT_LIMIT: u32 = 0x1_0000;

/// 並びの頭の一つ分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Piece {
    /// 行の終わり。
    Break,
    /// タブ。
    Tab,
    /// 幅の無い下線の印。
    Mark,
    /// 文字。
    Letter(u16),
}

/// 頭の文字 `first` と次の文字 `second` から始まる並びの初めの一つ分と、その文字の数。
///
/// # 契約
/// - 後: CR と LF は違う方が続けば二文字で一つの行の終わり。`marks` なら `&&` は二文字で一つの `&`、他の `&` は印。タブと他の文字は一文字 @kani(user_draw_text_piece) @test(sake::wizard drawcalc_matches_japanese_windows)
///
/// 篩型で絞らない: 文字はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u16, Option<u16>, bool) -> (Piece, usize))]
const fn piece(first: u16, second: Option<u16>, marks: bool) -> (Piece, usize) {
    let after = if let Some(second) = second { second } else { 0 };
    match first {
        0x0D => (Piece::Break, if after == 0x0A { 2 } else { 1 }),
        0x0A => (Piece::Break, if after == 0x0D { 2 } else { 1 }),
        0x09 => (Piece::Tab, 1),
        0x26 if marks && after == 0x26 => (Piece::Letter(0x26), 2),
        0x26 if marks => (Piece::Mark, 1),
        letter => (Piece::Letter(letter), 1),
    }
}

/// 行の頭から `at` 画素の所のタブの行き先。
///
/// # 契約
/// - 拒む: `at` が負か `step` が正でないか 32 ビットに収まらなければ `None`
/// - 後: `at` より大きい最小の `step` の倍数 @kani(user_draw_text_tab) @test(sake::wizard drawcalc_matches_japanese_windows)
///
/// 篩型で絞らない: 位置はどの値でも (溢れは断る)
#[flux_rs::spec(fn(i32, i32) -> Option<i32>)]
pub(super) const fn tab_stop(at: i32, step: i32) -> Option<i32> {
    if at < 0 || step <= 0 {
        return None;
    }
    match at.checked_rem(step) {
        Some(past) => match step.checked_sub(past) {
            Some(rest) => at.checked_add(rest),
            None => None,
        },
        None => None,
    }
}

/// 測った並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Measured {
    /// 一番長い行の幅。
    width: i32,
    /// 行の数 × 文字の列の高さ。
    height: i32,
    /// 行の終わりの他の文字があるか。
    drawn: bool,
}

/// 並び `text` を測る。
///
/// # 契約
/// - 拒む: DC でないか測っていない書体、測っていない文字、32 ビットに収まらない大きさ
/// - 後: 行の数 × tmHeight と一番長い行の幅 @test(sake::wizard drawcalc_matches_japanese_windows) @test(sake::wizard wiztext_matches_japanese_windows)
///
/// 篩型で絞らない: 並びはどの長さでも (溢れは断る)
#[flux_rs::spec(fn(&Ctx<User>, u32, &[u16], bool) -> Result<Measured, End>)]
fn measure(ctx: &Ctx<'_, '_, User>, dc: u32, text: &[u16], marks: bool) -> Result<Measured, End> {
    let too_wide = || unsupported(API, User32Case::DrawTextTooLong);
    let (line, average) = text_cell(ctx, API, dc)?;
    let step = average.checked_mul(8).ok_or_else(too_wide)?;
    let mut found = Measured { width: 0, height: line, drawn: false };
    let (mut at, mut across) = (0usize, 0i32);
    while let Some(&first) = text.get(at) {
        let (next, taken) = piece(first, text.get(at.wrapping_add(1)).copied(), marks);
        at = at.checked_add(taken).ok_or_else(too_wide)?;
        across = match next {
            Piece::Break => {
                found.height = found.height.checked_add(line).ok_or_else(too_wide)?;
                0
            }
            Piece::Tab => tab_stop(across, step).ok_or_else(too_wide)?,
            Piece::Mark => across,
            Piece::Letter(letter) => across.checked_add(text_letter(ctx, API, dc, letter)?).ok_or_else(too_wide)?,
        };
        found.drawn |= next != Piece::Break;
        found.width = found.width.max(across);
    }
    Ok(found)
}

/// 並び `text` の、折り返しから見た一つ分ずつ (& の印は除く)。
///
/// # 契約
/// - 拒む: DC でないか測っていない書体、測っていない文字
/// - 後: 行の終わり・タブ・幅と種類のある文字の並び @test(sake::wizard wraptext_matches_japanese_windows)
///
/// 篩型で絞らない: 並びはどの長さでも (並べるだけ)
#[flux_rs::spec(fn(&Ctx<User>, u32, &[u16], bool) -> Result<Vec<wrap::Glyph>, End>)]
fn glyphs(ctx: &Ctx<'_, '_, User>, dc: u32, text: &[u16], marks: bool) -> Result<Vec<wrap::Glyph>, End> {
    let refused = |case: User32Case| unsupported(API, case);
    let mut glyphs = Vec::with_capacity(text.len());
    let mut at = 0usize;
    while let Some(&first) = text.get(at) {
        let (next, taken) = piece(first, text.get(at.wrapping_add(1)).copied(), marks);
        at = at.checked_add(taken).ok_or(refused(User32Case::DrawTextTooLong))?;
        match next {
            Piece::Break => glyphs.push(wrap::Glyph::Break),
            Piece::Tab => glyphs.push(wrap::Glyph::Tab),
            Piece::Mark => {}
            Piece::Letter(letter) => glyphs.push(wrap::Glyph::Letter(text_letter(ctx, API, dc, letter)?, wrap::class_of(letter).map_err(refused)?)),
        }
    }
    Ok(glyphs)
}

/// 描く行一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Row {
    /// 行の上端。
    pub top: i64,
    /// 行の文字。
    pub text: Vec<u16>,
}

/// 並び `text` を DC の書体で幅 `width` で折り返した、上から順の行 (& は印にしない)。
///
/// # 契約
/// - 拒む: DC でないか測っていない書体、測っていない文字、タブのある並び、[`wrap::rows`] の拒むもの
/// - 後: 行ごとの文字と、行の番号 × tmHeight の上端。折り返した所の空白は消える @test(sake::wizard wizpaint_matches_japanese_windows)
///
/// 篩型で絞らない: 並びはどの長さでも (溢れは断る)
#[flux_rs::spec(fn(&Ctx<User>, Hgdi, &[u16], i32) -> Result<Vec<Row>, End>)]
pub(super) fn wrapped_rows(ctx: &Ctx<'_, '_, User>, dc: Hgdi, text: &[u16], width: i32) -> Result<Vec<Row>, End> {
    let refused = |case: User32Case| unsupported(API, case);
    let (line, average) = text_cell(ctx, API, dc.0)?;
    let glyphs = glyphs(ctx, dc.0, text, false)?;
    // 一つ分ずつの文字。行の終わり (CR LF) は二文字で一つ分。
    let mut letters = Vec::with_capacity(glyphs.len());
    let mut at = 0usize;
    while let Some(&first) = text.get(at) {
        let (next, taken) = piece(first, text.get(at.wrapping_add(1)).copied(), false);
        if next == Piece::Tab {
            return Err(refused(User32Case::TabInWrappedRow));
        }
        letters.push(first);
        at = at.checked_add(taken).ok_or(refused(User32Case::DrawTextTooLong))?;
    }
    let (mut rows, mut top) = (Vec::new(), 0i64);
    let step = average.checked_mul(8).ok_or(refused(User32Case::DrawTextTooLong))?;
    wrap::rows(&glyphs, width, step, |head, count, _| {
        let text = letters.iter().skip(head).take(count).copied().collect();
        rows.push(Row { top, text });
        top = top.saturating_add(i64::from(line));
        Ok(())
    }).map_err(refused)?;
    Ok(rows)
}

/// 並び `text` を幅 `width` で折り返して測る ([`wrap::wrapped`])。
///
/// # 契約
/// - 拒む: DC でないか測っていない書体、測っていない文字、[`wrap::wrapped`] の拒むもの
/// - 後: 折り返した行の数 × tmHeight と一番長い行の幅 @test(sake::wizard wraptext_matches_japanese_windows)
///
/// 篩型で絞らない: 並びはどの長さでも (溢れは断る)
#[flux_rs::spec(fn(&Ctx<User>, u32, &[u16], bool, i32) -> Result<Measured, End>)]
fn measure_wrapped(ctx: &Ctx<'_, '_, User>, dc: u32, text: &[u16], marks: bool, width: i32) -> Result<Measured, End> {
    let refused = |case: User32Case| unsupported(API, case);
    let too_wide = || refused(User32Case::DrawTextTooLong);
    let (line, average) = text_cell(ctx, API, dc)?;
    let step = average.checked_mul(8).ok_or_else(too_wide)?;
    let glyphs = glyphs(ctx, dc, text, marks)?;
    let found = wrap::wrapped(&glyphs, width, step).map_err(refused)?;
    let height = found.lines.checked_mul(line).ok_or_else(too_wide)?;
    Ok(Measured { width: found.width, height, drawn: glyphs.iter().any(|glyph| *glyph != wrap::Glyph::Break) })
}

/// 文字列の引数 `text` と長さ `count` の並び。
///
/// # 契約
/// - 拒む: -1 でない負の長さか [`TEXT_LIMIT`] を超える長さは DrawTextTooLong、読めなければ UnreadableDrawText
/// - 後: 長さが -1 なら 0 の前まで、他は長さの分の文字 @test(sake::wizard drawcalc_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地と長さはどの値でも (上限で断る)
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
    let bytes = abi::read_vec(process, ctx.env(), Va::new(text), limit.saturating_mul(2)).or_unsupported(API, User32Case::UnreadableDrawText)?;
    let mut units = Vec::with_capacity(limit);
    for &pair in bytes.as_chunks::<2>().0 {
        units.push(u16::from_le_bytes(pair));
    }
    Ok(units)
}

/// `DrawTextW(DC, 文字列, 長さ, 長方形, 旗)`。大きさだけを測る旗。
///
/// # 契約
/// - 拒む: 0x540・0x550・0xD40・0xD50 の他の旗、[`read_text`] と [`measure`] と [`measure_wrapped`] の拒むもの、折り返す長さ -1 の空の文字列、読めないか書けない長方形
/// - 後: 高さ (空なら 1) を返し、長方形の右と下を左と上に大きさを足した所にする。長さ 0 か、折り返す幅が正でなければ 1 を返して長方形は変えない。行の終わりの他の文字があれば最後のエラーは 0 @test(sake::wizard drawcalc_matches_japanese_windows) @test(sake::wizard wiztext_matches_japanese_windows) @test(sake::wizard wizfont_matches_japanese_windows) @test(sake::wizard wraptext_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 長方形を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hdc, Va, DataLength, Va, Flags)) -> Result<Reply, End>)]
fn draw_text_w(ctx: &mut Ctx<'_, '_, User>, (dc, text, count, rect, flags): (Hdc, Va, DataLength, Va, Flags)) -> Result<Reply, End> {
    let (dc, text, count, rect, flags) = (dc.0, text.get(), count.0, rect.get(), flags.0);
    if flags & !(NO_PREFIX | WORD_BREAK) != MEASURE {
        return Err(unsupported(API, User32Case::UnmeasuredDrawTextFlags));
    }
    if count == 0 {
        text_cell(ctx, API, dc)?;
        return Ok(Reply::Return(1));
    }
    let at = ctx.at();
    let Ok([left, top, limit, _]) = read_rect_16(ctx.core().process, ctx.env(), at, rect)? else { return Err(unsupported(API, User32Case::UnreadableRect)) };
    let room = (flags & WORD_BREAK != 0).then(|| limit.checked_sub(left).ok_or(unsupported(API, User32Case::DrawTextTooLong))).transpose()?;
    if room.is_some_and(|room| room <= 0) {
        text_cell(ctx, API, dc)?;
        return Ok(Reply::Return(1));
    }
    let units = read_text(ctx, text, count)?;
    if room.is_some() && units.is_empty() {
        return Err(unsupported(API, User32Case::UnmeasuredDrawTextFlags));
    }
    settle(ctx, (dc, rect), (left, top), (&units, flags & NO_PREFIX == 0), room)
}

/// 並び `units` (`marks` なら & は印) を、`room` があればその幅で折り返して測り、長方形 `rect` に書く。
///
/// # 契約
/// - 拒む: [`measure`] と [`measure_wrapped`] の拒むもの、書けない長方形
/// - 後: 高さ (空なら 1) を返し、長方形の右と下を `left` と `top` に大きさを足した所にする。行の終わりの他の文字があれば最後のエラーは 0 @test(sake::wizard drawcalc_matches_japanese_windows) @test(sake::wizard wraptext_matches_japanese_windows) @test(sake::wizard wizlist_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 長方形を書く途中で止まる
///
/// 篩型で絞らない: 番地と座標はどの値でも (溢れは断る)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32), (i32, i32), (&[u16], bool), Option<i32>) -> Result<Reply, End>)]
fn settle(ctx: &mut Ctx<'_, '_, User>, (dc, rect): (u32, u32), (left, top): (i32, i32), (units, marks): (&[u16], bool), room: Option<i32>) -> Result<Reply, End> {
    let mut found = match room {
        Some(room) => measure_wrapped(ctx, dc, units, marks, room)?,
        None => measure(ctx, dc, units, marks)?,
    };
    let answer = if units.is_empty() { 1 } else { found.height };
    if units.is_empty() {
        found.height = 0;
    }
    let (Some(right), Some(bottom)) = (left.checked_add(found.width), top.checked_add(found.height)) else { return Err(unsupported(API, User32Case::DrawTextTooLong)) };
    let bytes = super::Rect { left, top, right, bottom }.bytes();
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(rect), &bytes).or_unsupported(API, User32Case::UnwritableRect)?;
    if found.drawn && ctx.parts().1.texts.clears_error(false) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(answer.cast_unsigned()))
}

mod caption;
mod label;
mod row;
mod wrap;
#[cfg(kani)]
mod proofs;
