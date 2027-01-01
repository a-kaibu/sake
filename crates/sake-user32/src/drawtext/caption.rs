//! パネルの見出しを描く DrawTextA (VCL の TPanel。旗は DT_VCENTER | DT_EXPANDTABS と、左・中央・右のどれか)。
//!
//! 808 の日本語版 Windows (guest/drawpanel.ja-golden) で測った規則:
//! - 答えは行の数 × tmHeight。長方形は変えず、描けば最後のエラーは 0 になる。長さ 0 は 0、長さ -1 の空の文字列は 1 を返して何も変えない。
//! - DT_SINGLELINE が無いので、DT_VCENTER は働かず、上端から描く。行の終わりとタブは大きさを測る [`super`] と同じ。
//! - 中央は、残りの幅の半分 (負でも小さい方へ丸める) だけ右から始める。長方形より広い行は左へはみ出し、文字は長方形の中だけに描く。
//! - `&` の次の文字の下の、基線から 1 行空けた 1 行に、文字の進みの幅の下線を引く。

use sake_num::{Absent, OrAbsent as _};
use sake_user32_core::extents::lines_height;
use super::super::User;
use super::super::needs::{self, text_cell, text_letter};
use super::{TEXT_LIMIT, label, refused, row, wrapped};
use sake_user32_core::drawtext::{Align, Laid, Line, Lines, Metrics, Piece, Refusal, Shape, TabStep, pieces, placed};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{read_rect_16, unsupported};
use sake::win::args::{DataLength, Flags, Hdc};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;
use sake_gdi32::look::{Op, Smoothing};
use sake_gdi32::surface::{Area, Rgb};
use sake::win::kernel32::codepage;

/// 関数の名前。
pub(super) const API: &str = "DrawTextA";

/// DC `dc` の書体で並べた、文字 `text` の行 (`marks` なら & は下線の印)。
///
/// # 契約
/// - 拒む: 測っていない文字、32 ビットに収まらない幅、文字の前でない印と二つ目の印
/// - 後: 上から順の行と、一行の高さ @test(sake::guests japan::drawpanel::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, u32, &[u16], bool) -> Result<(Vec<Line>, i32), End>)]
pub(crate) fn lines(ctx: &Ctx<'_, '_, User>, dc: u32, text: &[u16], marks: bool) -> Result<(Vec<Line>, i32), End> {
    let (height, average) = text_cell(ctx, API, dc)?;
    let step = TabStep::of(average).ok_or_else(|| refused(API, Refusal::TooLong))?;
    let mut lines = Lines::new(step);
    let mut kerns = super::kerns(ctx, API, dc, text, marks)?.into_iter();
    for next in pieces(text, marks) {
        let next = match next {
            Piece::Break => Laid::Break,
            Piece::Tab => Laid::Tab,
            Piece::Mark => Laid::Mark,
            Piece::Letter(letter) => Laid::Letter { letter, width: text_letter(ctx, API, dc, letter)?, kern: kerns.next().absent(Absent::PastEnd, 0) },
        };
        lines.put(next).map_err(|why| refused(API, why))?;
    }
    Ok((lines.finish().map_err(|why| refused(API, why))?, height))
}

/// 長方形 `room` に描く `lines` の絵。
///
/// # 契約
/// - 拒む: 文字集合に無い文字
/// - 後: 長方形で切る絵と、行ごとの文字と下線 @test(sake::guests japan::drawpanel::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&[Line], Area, Align, Metrics, Rgb, sake::run::CodePage) -> Option<Vec<Op>>)]
pub(crate) fn picture(lines: &[Line], room: Area, align: Align, metrics: Metrics, color: Rgb, code_page: sake::run::CodePage) -> Option<Vec<Op>> {
    let mut ops = vec![Op::Within(room)];
    ops.extend(shapes(lines, room, align, metrics, color, code_page)?);
    Some(ops)
}

/// [`picture`] の、長方形で切らない絵。
///
/// # 契約
/// - 拒む: 文字集合に無い文字
/// - 後: 行ごとの文字と下線 @test(sake::guests wrapdraw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Line], Area, Align, Metrics, Rgb, sake::run::CodePage) -> Option<Vec<Op>>)]
pub(super) fn shapes(lines: &[Line], room: Area, align: Align, metrics: Metrics, color: Rgb, code_page: sake::run::CodePage) -> Option<Vec<Op>> {
    let mut ops = Vec::new();
    for shape in placed(lines, room, align, metrics) {
        ops.push(match shape {
            Shape::Text { at, letters } => Op::Text((at.x, at.y), codepage::ansi(letters, code_page)?, color, Smoothing::Font),
            Shape::Underline(area) => Op::Fill(area, color),
        });
    }
    Some(ops)
}

/// 文字列の引数 `text` と長さ `count` のバイト。
///
/// # 契約
/// - 拒む: -1 でない負の長さか [`TEXT_LIMIT`] を超える長さは DrawTextTooLong、読めなければ UnreadableDrawText
/// - 後: 長さが -1 なら 0 の前まで、他は長さの分 @test(sake::guests japan::drawpanel::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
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

/// 描く旗の並べ方。
#[derive(Clone, Copy, Debug)]
enum Layout {
    /// 見出し。
    Caption(Align),
    /// 折り返し。
    Wrapped(wrapped::Style),
}

/// 描く前に決まること。
#[derive(Debug)]
pub(super) enum Opening {
    /// 描かずに返す答え。
    Answered(u32),
    /// 描く文字列のバイトと、長方形の左・上・右・下。
    Text(Vec<u8>, [i32; 4]),
}

/// 長さ `count` の文字列 `text` を長方形 `rect` に描く前の読み出し。
///
/// # 契約
/// - 拒む: [`read`] の拒むもの、読めない長方形
/// - 後: 長さ 0 なら 0、空の文字列なら 1 を答えとし、他は文字列と長方形 @test(sake::guests japan::drawpanel::the_japanese_host_matches_windows) @test(sake::guests wrapdraw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Opening, End>)]
pub(super) fn opening(ctx: &mut Ctx<'_, '_, User>, (text, count, rect): (u32, u32, u32)) -> Result<Opening, End> {
    if count == 0 {
        return Ok(Opening::Answered(0));
    }
    let bytes = read(ctx, text, count)?;
    if bytes.is_empty() {
        return Ok(Opening::Answered(1));
    }
    let at = ctx.at();
    let Ok(sides) = read_rect_16(ctx.core().process, ctx.env(), at, rect)? else { return Err(unsupported(API, User32Case::UnreadableRect)) };
    Ok(Opening::Text(bytes, sides))
}

/// `DrawTextA(DC, 文字列, 長さ, 長方形, 旗)`。パネルの見出しを描く旗と、ラベルを測る旗と、一覧の行を描くか測る旗 ([`row`])。
///
/// # 契約
/// - 拒む: 0x44・0x45・0x46 と [`label::FLAGS`] と大きさを測る旗 ([`super::measuring`]) と [`row::style_of`] と [`wrapped::style_of`] の他の旗、[`label::measure`] と [`row::draw`] と [`wrapped::draw`] の拒むもの、背景を塗る DC と TA_* のある DC、空の長方形に描く文字、[`read`] と [`lines`] の拒むもの、読めない長方形
/// - 後: 上の規則の答えと絵 @test(sake::guests japan::drawpanel::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hdc, Va, DataLength, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn draw_text_a(ctx: &mut Ctx<'_, '_, User>, args: (Hdc, Va, DataLength, Va, Flags)) -> Result<Reply, End> {
    let (Hdc(dc), text, DataLength(count), rect, Flags(flags)) = args;
    let (text, rect) = (text.get(), rect.get());
    if let Some(style) = row::style_of(flags) {
        return row::draw(ctx, style, (dc, text, count, rect));
    }
    if flags == label::FLAGS && label::plain(&read(ctx, text, count)?) {
        return label::measure(ctx, (dc, text, count, rect));
    }
    if super::measuring(flags) {
        return super::calculate(ctx, super::Encoding::Ansi, args);
    }
    let layout = match wrapped::style_of(flags) {
        Some(style) => Layout::Wrapped(style),
        None => Layout::Caption(Align::of(flags).ok_or(unsupported(API, User32Case::UnmeasuredDrawTextFlags))?),
    };
    let cell = text_cell(ctx, API, dc)?;
    let (bytes, sides) = match opening(ctx, (text, count, rect))? {
        Opening::Answered(answer) => return Ok(Reply::Return(answer)),
        Opening::Text(bytes, sides) => (bytes, sides),
    };
    let align = match layout {
        Layout::Caption(align) => align,
        Layout::Wrapped(style) => return wrapped::draw(ctx, style, Hgdi(dc), (&bytes, sides), cell),
    };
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
    let ops = picture(&lines, Area { left, top, right, bottom }, align, Metrics { height: i64::from(height), ascent }, color, code_page).ok_or_else(letterless)?;
    painted(ctx, Hgdi(dc), &ops, (height, lines.len()))
}

/// 絵 `ops` を DC に描き、高さ `height` の行 `count` 行の高さを返す。
///
/// # 契約
/// - 拒む: 32 ビットに収まらない高さは DrawTextTooLong、描けない絵
/// - 後: 最後のエラーは 0 になり、行の数 × 高さを返す @test(sake::guests japan::drawpanel::the_japanese_host_matches_windows) @test(sake::guests wrapdraw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi, &[Op], (i32, usize)) -> Result<Reply, End>)]
pub(super) fn painted(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi, ops: &[Op], (height, count): (i32, usize)) -> Result<Reply, End> {
    needs::draw_look(ctx, dc, ops)?;
    needs::text_measured(ctx)?;
    let total = lines_height(height, count).ok_or(unsupported(API, User32Case::DrawTextTooLong))?;
    Ok(Reply::Return(total.cast_unsigned()))
}
