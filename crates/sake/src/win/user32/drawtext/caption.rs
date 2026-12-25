//! パネルの見出しを描く DrawTextA (VCL の TPanel。旗は DT_VCENTER | DT_EXPANDTABS と、左・中央・右のどれか)。
//!
//! 808 の日本語版 Windows (guest/drawpanel.ja-golden) で測った規則:
//! - 答えは行の数 × tmHeight。長方形は変えず、描けば最後のエラーは 0 になる。長さ 0 は 0、長さ -1 の空の文字列は 1 を返して何も変えない。
//! - DT_SINGLELINE が無いので、DT_VCENTER は働かず、上端から描く。行の終わりとタブは大きさを測る [`super`] と同じ。
//! - 中央は、残りの幅の半分 (負でも小さい方へ丸める) だけ右から始める。長方形より広い行は左へはみ出し、文字は長方形の中だけに描く。
//! - `&` の次の文字の下の、基線から 1 行空けた 1 行に、文字の進みの幅の下線を引く。

use super::super::User;
use super::super::needs::{self, text_cell, text_letter};
use super::{Piece, TEXT_LIMIT, label, piece, row, tab_stop};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{read_rect_16, unsupported};
use crate::win::args::{DataLength, Flags, Hdc};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdi32::Hgdi;
use crate::win::gdi32::look::{Op, Smoothing};
use crate::win::gdi32::surface::{Area, Rgb};
use crate::win::kernel32::codepage;

/// 関数の名前。
pub(super) const API: &str = "DrawTextA";
/// DT_VCENTER | DT_EXPANDTABS。
const CAPTION: u32 = 0x44;
/// 基線と下線の間の行。
const UNDERLINE: i64 = 1;

/// 行の揃え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Align {
    /// DT_LEFT。
    Left,
    /// DT_CENTER。
    Center,
    /// DT_RIGHT。
    Right,
}

/// 旗 `flags` の揃え方。
///
/// # 契約
/// - 拒む: 測った三つの他の旗は `None`
/// - 後: DT_VCENTER | DT_EXPANDTABS の他のビットが 0 なら左、1 なら中央、2 なら右 @kani(user_caption_align)
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> Option<Align>)]
const fn align_of(flags: u32) -> Option<Align> {
    match flags ^ CAPTION {
        0 => Some(Align::Left),
        1 => Some(Align::Center),
        2 => Some(Align::Right),
        _ => None,
    }
}

/// 左端 `left`、右端 `right` の中の、幅 `width` の行の始まり。
///
/// # 契約
/// - 後: 左はそのまま、右は右端から幅を引いた所、中央は残りの幅の半分 (負でも小さい方へ丸める) だけ右 @kani(user_caption_start)
///
/// 篩型で絞らない: 座標はどの値でも (飽和する)
#[must_use]
#[flux_rs::spec(fn(Align, i64, i64, i64) -> i64)]
const fn start(align: Align, left: i64, right: i64, width: i64) -> i64 {
    let spare = right.saturating_sub(left).saturating_sub(width);
    match align {
        Align::Left => left,
        Align::Center => left.saturating_add(spare >> 1),
        Align::Right => left.saturating_add(spare),
    }
}

/// 一行の中の、続く文字の並び。
struct Run {
    /// 行の頭からの位置。
    at: i64,
    /// 文字。
    letters: Vec<u16>,
}

/// 描く行。
#[derive(Default)]
pub(super) struct Line {
    /// 続く文字の並び (タブで分かれる)。
    runs: Vec<Run>,
    /// 幅。
    pub(super) width: i32,
    /// 下線の、行の頭からの位置と幅。
    pub(super) mark: Option<(i64, i64)>,
}

/// DC `dc` の書体で並べた、文字 `text` の行 (`marks` なら & は下線の印)。
///
/// # 契約
/// - 拒む: 測っていない文字、32 ビットに収まらない幅、文字の前でない印と二つ目の印
/// - 後: 上から順の行と、一行の高さ @test(sake::wizard drawpanel_matches_japanese_windows)
///
/// 篩型で絞らない: 並びはどの長さでも (溢れは断る)
#[flux_rs::spec(fn(&Ctx<User>, u32, &[u16], bool) -> Result<(Vec<Line>, i32), End>)]
pub(super) fn lines(ctx: &Ctx<'_, '_, User>, dc: u32, text: &[u16], marks: bool) -> Result<(Vec<Line>, i32), End> {
    let too_long = || unsupported(API, User32Case::DrawTextTooLong);
    let (height, average) = text_cell(ctx, API, dc)?;
    let step = average.checked_mul(8).ok_or_else(too_long)?;
    let (mut done, mut line) = (Vec::new(), Line::default());
    let (mut at, mut open, mut marked, mut count) = (0usize, false, false, 0u32);
    while let Some(&first) = text.get(at) {
        let (next, taken) = piece(first, text.get(at.wrapping_add(1)).copied(), marks);
        at = at.checked_add(taken).ok_or_else(too_long)?;
        if marked && !matches!(next, Piece::Letter(_)) || count > 1 {
            return Err(unsupported(API, User32Case::UnmeasuredDrawTextMark));
        }
        match next {
            Piece::Break => {
                done.push(core::mem::take(&mut line));
                open = false;
            }
            Piece::Tab => {
                line.width = tab_stop(line.width, step).ok_or_else(too_long)?;
                open = false;
            }
            Piece::Mark => {
                marked = true;
                count = count.saturating_add(1);
            }
            Piece::Letter(letter) => {
                let (from, across) = (line.width, text_letter(ctx, API, dc, letter)?);
                line.width = from.checked_add(across).ok_or_else(too_long)?;
                if marked {
                    line.mark = Some((i64::from(from), i64::from(across)));
                    marked = false;
                }
                match line.runs.last_mut() {
                    Some(run) if open => run.letters.push(letter),
                    _ => line.runs.push(Run { at: i64::from(from), letters: vec![letter] }),
                }
                open = true;
            }
        }
    }
    if marked {
        return Err(unsupported(API, User32Case::UnmeasuredDrawTextMark));
    }
    done.push(line);
    Ok((done, height))
}

/// 長方形 `room` に描く `lines` の絵 (`height` は一行の高さ、`ascent` は行の上端から基線まで)。
///
/// # 契約
/// - 拒む: 文字集合に無い文字
/// - 後: 長方形で切る絵と、行ごとの文字と下線 @test(sake::wizard drawpanel_matches_japanese_windows)
///
/// 篩型で絞らない: 座標はどの値でも (飽和する)
#[flux_rs::spec(fn(&[Line], Area, Align, (i64, i64), Rgb, crate::run::CodePage) -> Option<Vec<Op>>)]
pub(super) fn picture(lines: &[Line], room: Area, align: Align, (height, ascent): (i64, i64), color: Rgb, code_page: crate::run::CodePage) -> Option<Vec<Op>> {
    let (mut ops, mut top) = (vec![Op::Within(room)], room.top);
    for line in lines {
        let from = start(align, room.left, room.right, i64::from(line.width));
        for run in &line.runs {
            ops.push(Op::Text((from.saturating_add(run.at), top), codepage::ansi(&run.letters, code_page)?, color, Smoothing::Font));
        }
        if let Some((at, width)) = line.mark {
            let (left, row) = (from.saturating_add(at), top.saturating_add(ascent).saturating_add(UNDERLINE));
            ops.push(Op::Fill(Area { left, top: row, right: left.saturating_add(width), bottom: row.saturating_add(1) }, color));
        }
        top = top.saturating_add(height);
    }
    Some(ops)
}

/// 文字列の引数 `text` と長さ `count` のバイト。
///
/// # 契約
/// - 拒む: -1 でない負の長さか [`TEXT_LIMIT`] を超える長さは DrawTextTooLong、読めなければ UnreadableDrawText
/// - 後: 長さが -1 なら 0 の前まで、他は長さの分 @test(sake::wizard drawpanel_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地と長さはどの値でも (上限で断る)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32) -> Result<Vec<u8>, End>)]
pub(super) fn read(ctx: &mut Ctx<'_, '_, User>, text: u32, count: u32) -> Result<Vec<u8>, End> {
    let too_long = || unsupported(API, User32Case::DrawTextTooLong);
    let process = ctx.core().process;
    let limit = usize::try_from(if count == u32::MAX { TEXT_LIMIT } else { count }).ok().filter(|_| count == u32::MAX || count <= TEXT_LIMIT).ok_or_else(too_long)?;
    if count == u32::MAX {
        return abi::read_c_string(process, ctx.env(), Va::new(text), limit).or_unsupported(API, User32Case::UnreadableDrawText)?.ok_or_else(too_long);
    }
    abi::read_vec(process, ctx.env(), Va::new(text), limit).or_unsupported(API, User32Case::UnreadableDrawText)
}

/// `DrawTextA(DC, 文字列, 長さ, 長方形, 旗)`。パネルの見出しを描く旗と、ラベルを測る旗と、一覧の行を描くか測る旗 ([`row`])。
///
/// # 契約
/// - 拒む: 0x44・0x45・0x46 と [`label::FLAGS`] と [`row::style_of`] の他の旗、[`label::measure`] と[`row::draw`] の拒むもの、背景を塗る DC と TA_* のある DC、空の長方形に描く文字、[`read`] と [`lines`] の拒むもの、読めない長方形
/// - 後: 上の規則の答えと絵 @test(sake::wizard drawpanel_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hdc, Va, DataLength, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn draw_text_a(ctx: &mut Ctx<'_, '_, User>, (dc, text, count, rect, flags): (Hdc, Va, DataLength, Va, Flags)) -> Result<Reply, End> {
    let (dc, text, count, rect, flags) = (dc.0, text.get(), count.0, rect.get(), flags.0);
    if let Some(style) = row::style_of(flags) {
        return row::draw(ctx, style, (dc, text, count, rect));
    }
    if flags == label::FLAGS {
        return label::measure(ctx, (dc, text, count, rect));
    }
    let align = align_of(flags).ok_or(unsupported(API, User32Case::UnmeasuredDrawTextFlags))?;
    text_cell(ctx, API, dc)?;
    if count == 0 {
        return Ok(Reply::Return(0));
    }
    let bytes = read(ctx, text, count)?;
    if bytes.is_empty() {
        return Ok(Reply::Return(1));
    }
    let at = ctx.at();
    let Ok(sides) = read_rect_16(ctx.core().process, ctx.env(), at, rect)? else { return Err(unsupported(API, User32Case::UnreadableRect)) };
    let [left, top, right, bottom] = sides.map(i64::from);
    let Some((color, None)) = needs::text_colors(ctx, Hgdi(dc)) else { return Err(unsupported(API, User32Case::UnmeasuredDrawTextDc)) };
    if right <= left || bottom <= top {
        return Err(unsupported(API, User32Case::UnmeasuredDrawTextRoom));
    }
    let code_page = ctx.core().code_page;
    let letterless = || unsupported(API, User32Case::UnreadableDrawText);
    let units = codepage::wide(&bytes, code_page).ok_or_else(letterless)?;
    let (lines, height) = lines(ctx, dc, &units, true)?;
    let ascent = needs::text_size(ctx, Hgdi(dc), &[])?.ascent;
    let ops = picture(&lines, Area { left, top, right, bottom }, align, (i64::from(height), ascent), color, code_page).ok_or_else(letterless)?;
    needs::draw_look(ctx, Hgdi(dc), &ops)?;
    if ctx.parts().1.texts.clears_error(false) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    let total = i32::try_from(lines.len()).ok().and_then(|count| height.checked_mul(count)).ok_or(unsupported(API, User32Case::DrawTextTooLong))?;
    Ok(Reply::Return(total.cast_unsigned()))
}

#[cfg(kani)]
mod proofs;
