//! 文字のレイアウトの組み立て: 文字列を書体の並びに分け、グリフと送り幅を書体のファイルから求めて、文字のまとまりにする。
//!
//! 書体は、範囲の家族が文字を持てばその書体、無ければ [`super::mapchars::covering`] の代わりの書体。改行・タブ・折り返せるハイフン・幅の無い空白は
//! 字を描かず、範囲の家族の書体に留まる (guest/dwlines.golden)。

use sake_num::{Absent, OrAbsent as _};
use super::Dwrite;
use super::cases::DwriteCase;
use super::collection::{families, usual_families};
use super::compatible::Fit;
use super::fallback::Halt;
use sake_dwrite_core::units::{character, is_selector};
use super::fonts::{BOLD, FamilyRow, Look, family_named};
use super::format::Choice;
use sake_dwrite_core::compositions::composed;
use sake_dwrite_core::grains::{Grain, grains};
use super::layout::measured::{Measured, conditioned};
use sake_dwrite_core::marks::is_mark;
use sake_dwrite_core::place::Rise;
use super::layout::state::{Compatible, Layout, Style};
use sake_dwrite_core::wrap::{Cluster, Role};
use super::mapchars::{Cover, Spoken, Wish, covering, tongue_of};
use super::matching::{Shape, first_match};
use super::needs;
use super::text::measured;
use sake::end::End;
use sake::guest::host_len;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_shape::{Glyph, substituted};

/// 描く一つのグリフ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Drawn {
    /// グリフの番号。
    pub(super) glyph: u16,
    /// 送り幅 (字の間隔を除く)。
    pub(super) advance: f32,
}

/// 一つのまとまりと、その字。
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Piece {
    /// 行分けの寸法 (字の間隔を含む幅)。
    pub(super) cluster: Cluster,
    /// 書体の上がりと下がり。
    pub(super) rise: Rise,
    /// 字の大きさ。
    pub(super) size: f32,
    /// 書体。
    pub(super) look: Look,
    /// 初めのグリフの、まとまりの左の端からのずれ (字の間隔と両端揃えの、前の縁の幅)。
    pub(super) shift: f32,
    /// 初めの文字。
    pub(super) point: u32,
    /// 描くグリフ。
    pub(super) drawn: Vec<Drawn>,
    /// 行の中のオブジェクトか切り詰めの印 (字のまとまりは 0)。
    pub(super) object: u32,
}

/// 一つの書体で書く、続く文字。
#[derive(Debug)]
struct Strip<'a> {
    /// 初めの単位の位置。
    first: usize,
    /// 終わりの単位の位置。
    end: usize,
    /// 書式。
    style: &'a Style,
    /// 書体。
    look: Look,
    /// 字を描かない文字か。
    bare: bool,
    /// 行の中のオブジェクト (字の並びは 0)。
    object: u32,
}

/// 字を描かない文字か。
///
/// # 契約
/// - 後: 改行・タブ・折り返せるハイフン・幅の無い空白なら真 @kani(dwrite_typeset_characters) @test(sake::guests dwlines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字はどの値でも (比べるだけ)
pub(super) const fn is_bare(point: u32) -> bool {
    matches!(point, 0x09..=0x0D | 0x85 | 0xAD | 0x200B | 0x2028 | 0x2029)
}

/// 書体 `look` の、大きさ `size` での上がり (行の間を含む) と下がり。
///
/// # 契約
/// - 後: 設計の寸法に比例した値 @test(sake::guests dwheight::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (計算するだけ)
fn rise_of(look: Look, size: f32, gap: bool) -> Rise {
    let [unit, ascent, descent, between, ..] = look.row.metrics;
    let scaled = |units: f32| units * size / f32::from(unit);
    let between = if gap { f32::from(between.cast_signed()) } else { 0.0 };
    Rise { ascent: scaled(f32::from(ascent) + between), descent: scaled(f32::from(descent)) }
}

/// 書体 `look` の大きさ `size` の行の寸法と、GDI に合わせるなら送り幅の元。
///
/// # 契約
/// - 拒む: [`Fit::new`] と [`Fit::rise`] の `End`
/// - 後: 合わせないレイアウトは [`rise_of`]、合わせるレイアウトは画素に合わせた寸法 @test(sake::guests dwgdilay::the_default_host_matches_windows)
/// - 失敗: 何も変えない
fn risen<'a>(ctx: &'a Ctx<'_, '_, Dwrite>, api: &'static str, compatible: Option<Compatible>, (look, size): (Look, f32), gap: bool) -> Result<(Rise, Option<Fit<'a>>), End> {
    let Some(compatible) = compatible else { return Ok((rise_of(look, size, gap), None)) };
    let fit = Fit::new(ctx, api, compatible, look, size, gap)?;
    let [_, ascent, descent, ..] = look.row.metrics;
    Ok((fit.rise(api, [ascent, descent])?, Some(fit)))
}

/// 範囲の書式 `style` の家族と、頼まれた形に最も合う書体。
///
/// # 契約
/// - 拒む: 集まりに無い家族か、書体の無い家族なら `End`
/// - 後: 家族の行と書体 @test(sake::guests dwheight::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn base_of(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, factory: u32, style: &Style) -> Result<(&'static FamilyRow, Look), End> {
    let rows = if style.collection == 0 { usual_families(ctx, api, factory)? } else { families(ctx, api, style.collection)? };
    let row = family_named(rows, &style.family).and_then(|index| rows.get(index)).ok_or(unsupported(api, DwriteCase::AbsentLayoutFamily))?;
    let look = first_match(row, wanted(style)).ok_or(unsupported(api, DwriteCase::EmptyFamily))?;
    Ok((row, look))
}

/// 書式 `style` の頼む形。
///
/// # 契約
/// - 後: 太さ・幅・傾き @test(sake::guests dwlines::the_default_host_matches_windows)
const fn wanted(style: &Style) -> Shape {
    Shape { weight: style.weight.cast_signed(), stretch: style.stretch.cast_signed(), style: style.slant.cast_signed() }
}

/// レイアウト `layout` の文字列を、書体の並びに分ける。
///
/// # 契約
/// - 拒む: [`base_of`] と [`covering`] の `End`。どの書体も持たない文字なら `End`
/// - 後: 文字列の初めからの、隙間の無い並び。書式の範囲を跨がない @test(sake::guests dwlines::the_default_host_matches_windows)
/// - 失敗: 何も変えない
fn strips<'a>(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, layout: &'a Layout) -> Result<Vec<Strip<'a>>, End> {
    let mut strips: Vec<Strip<'a>> = Vec::new();
    for span in layout.styles.all() {
        let (mut at, end) = (host_len(span.first), host_len(span.end).min(layout.text.len()));
        if at >= end {
            break;
        }
        let style = span.value;
        let (row, base) = base_of(ctx, api, layout.factory, style)?;
        if style.inline != 0 {
            strips.push(Strip { first: at, end, style, look: base, bare: false, object: style.inline });
            continue;
        }
        let start = strips.len();
        while let Some((point, width)) = layout.text.get(at..end).and_then(character) {
            let next = at.saturating_add(width);
            if is_bare(point) {
                strips.push(Strip { first: at, end: next, style, look: base, bare: true, object: 0 });
                at = next;
                continue;
            }
            let mut stop = next;
            while let Some((_, width)) = layout.text.get(stop..end).and_then(character).filter(|(point, _)| !is_bare(*point)) {
                stop = stop.saturating_add(width);
            }
            let text = layout.text.get(at..stop).absent_default(Absent::PastEnd).to_vec();
            let tongue = tongue_of(ctx.core().code_page, style.locale.clone()).ok_or(unsupported(api, DwriteCase::StrangeSource))?;
            let wish = Wish { factory: layout.factory, base: Some(row), wanted: wanted(style), tongue: Some(Spoken { tongue, reach: text.len() }), length: text.len(), answers: &[text] };
            let (taken, look) = match covering(ctx, wish) {
                Ok(Some((taken, Cover::Base(_, look) | Cover::Stand(_, look)))) => (taken, look),
                Ok(Some((_, Cover::Nothing(_))) | None) | Err(Halt::Text(_) | Halt::Locale) => return Err(unsupported(api, DwriteCase::UncoveredCharacter)),
                Err(Halt::End(end)) => return Err(end),
            };
            let reached = at.saturating_add(taken);
            match strips.get_mut(start..).and_then(|strips| strips.last_mut()) {
                Some(before) if before.look == look && !before.bare && before.object == 0 => before.end = reached,
                Some(_) | None => strips.push(Strip { first: at, end: reached, style, look, bare: false, object: 0 }),
            }
            at = reached;
        }
    }
    Ok(strips)
}

/// 並び `strip` の文字のまとまり `grains` の、組み替えたグリフと送り幅。`usize` は元の文字の数。
///
/// # 契約
/// - 拒む: 機械に無いか読めない書体のファイル、用字系の決まる文字の無い段落の、書体が結合する記号とするグリフ、[`substituted`] の組み立てられない並びなら `End`
/// - 後: 記号を全て合成できる字は合成した字のグリフ、異体字の選択は前のグリフに入る。ZWJ は幅 0 の空白のグリフ。書体が結合する記号とするグリフは幅 0。太く模倣した書体の送り幅は em の 1/50 の単位だけ広い @test(sake::guests dwlines::the_default_host_matches_windows)
/// - 失敗: 何も変えない
fn drawn(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, strip: &Strip<'_>, fit: Option<&Fit<'_>>, grains: &[Grain]) -> Result<Vec<(Drawn, usize)>, End> {
    const SPACE: u32 = 0x20;
    let broken = || unsupported(api, DwriteCase::BrokenFontFile);
    let (file, face) = needs::font_file(ctx, api, strip.look)?;
    let (mut glyphs, mut followers) = (Vec::new(), Vec::new());
    let mut points = Vec::new();
    for grain in grains {
        let whole = composed(&grain.points).and_then(|made| file.glyph(face, made)).filter(|glyph| *glyph != 0);
        for (at, point) in grain.points.iter().enumerate() {
            points.push((*point, grain.settled));
            let follows = is_selector(*point) || whole.is_some() && at > 0;
            if follows && glyphs.is_empty() {
                return Err(unsupported(api, DwriteCase::UncoveredCharacter));
            }
            if follows {
                followers.push(glyphs.len());
            } else if let Some(glyph) = whole {
                glyphs.push(glyph);
            } else {
                glyphs.push(file.glyph(face, if *point == 0x200D { SPACE } else { *point }).ok_or_else(broken)?);
            }
        }
    }
    let joiner = file.glyph(face, SPACE).ok_or_else(broken)?;
    let mut run = match file.table(face, *b"GSUB") {
        Some(table) => substituted(table, file.table(face, *b"GDEF"), &glyphs).ok_or_else(broken)?,
        None => glyphs.iter().map(|glyph| Glyph { glyph: *glyph, points: 1 }).collect(),
    };
    let mut seen = 0_usize;
    for glyph in &mut run {
        let end = seen.saturating_add(glyph.points);
        glyph.points = glyph.points.saturating_add(followers.iter().filter(|at| seen < **at && **at <= end).count());
        seen = end;
    }
    let [unit, ..] = strip.look.row.metrics;
    let unit = f32::from(unit);
    let bolder = if strip.look.simulations() & BOLD == 0 { 0.0 } else { (unit / 50.0).round_ties_even() };
    let mut made = Vec::with_capacity(run.len());
    let mut points = points.into_iter();
    let marks = file.table(face, *b"GDEF");
    let mut settled = false;
    for Glyph { glyph, points: count } in run {
        let mut first = None;
        for at in 0..count {
            let point;
            (point, settled) = points.next().absent(Absent::Empty, (SPACE, settled));
            first = if at == 0 { Some(point) } else { first };
        }
        let marks = match marks {
            Some(table) => is_mark(table, glyph).ok_or_else(broken)?,
            None => false,
        };
        if marks && !settled {
            return Err(unsupported(api, DwriteCase::UnsettledMark));
        }
        // 横の送り幅だけを読む (設計の寸法 `extent` は縦の表を求め、Segoe UI には無い)。
        let advances = &file.faces.get(face).ok_or_else(broken)?.advances;
        let width = *advances.get(usize::from(glyph)).or_else(|| advances.last()).ok_or_else(broken)?;
        let advance = match fit {
            _ if marks || first == Some(0x200D) && glyph == joiner => 0.0,
            Some(fit) => fit.advance(api, glyph, width)?,
            None => (f32::from(width) + bolder) * strip.style.size / unit,
        };
        made.push((Drawn { glyph, advance }, count));
    }
    Ok(made)
}

/// 文字列 `text` の文字の並び。
///
/// # 契約
/// - 後: 初めからの順の文字 @test(sake::guests dwlines::the_default_host_matches_windows)
pub(super) fn text_points(text: &[u16]) -> Vec<u32> {
    let (mut rest, mut points) = (text, Vec::new());
    while let Some((point, width)) = character(rest) {
        rest = rest.get(width..).absent_default(Absent::PastEnd);
        points.push(point);
    }
    points
}

/// 並び `strip` のまとまり。`grains` は並びの範囲の文字のまとまりで、組み替えたグリフと境が揃う所だけで分かれる。
///
/// # 契約
/// - 拒む: [`drawn`] の `End`
/// - 後: 字を描かない並びは幅 0。他は字の送り幅の和 (間隔の最小より小さければ最小) に前と後ろの間隔を足した幅。合字のまとまりの役目は初めの、折り返しの印は終わりのもの @test(sake::guests dwlines::the_default_host_matches_windows)
/// - 失敗: 何も変えない
fn joined(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, (strip, rise, backward): (&Strip<'_>, Rise, bool), fit: Option<&Fit<'_>>, grains: &[Grain]) -> Result<Vec<Piece>, End> {
    let size = strip.style.size;
    let run = if strip.bare { Vec::new() } else { drawn(ctx, api, strip, fit, grains)? };
    let mut run = run.into_iter().peekable();
    let (mut taken, mut covered) = (0_usize, 0_usize);
    let mut pieces: Vec<Piece> = Vec::new();
    let mut open = false;
    for grain in grains {
        covered = covered.saturating_add(grain.points.len());
        let mut glyphs = Vec::new();
        while let Some((glyph, count)) = run.next_if(|(_, count)| taken < covered || *count == 0) {
            taken = taken.saturating_add(count);
            glyphs.push(glyph);
        }
        if open && let Some(piece) = pieces.last_mut() {
            piece.cluster.length = piece.cluster.length.saturating_add(grain.length);
            piece.cluster.wraps = grain.wraps;
            piece.drawn.extend(glyphs);
        } else {
            let cluster = Cluster { width: 0.0, length: grain.length, role: grain.role, wraps: grain.wraps, forced: false };
            pieces.push(Piece { cluster, rise, size, look: strip.look, shift: 0.0, point: grain.points.first().copied().absent_default(Absent::Empty), drawn: glyphs, object: 0 });
        }
        open = taken > covered;
    }
    if !strip.bare {
        let [leading, trailing, least] = strip.style.gaps;
        for piece in &mut pieces {
            let advance: f32 = piece.drawn.iter().map(|drawn| drawn.advance).sum();
            piece.cluster.width = advance.max(least) + leading + trailing;
            let before = if backward { trailing } else { leading };
            piece.shift = before + (advance.max(least) - advance) / 2.0;
        }
    }
    Ok(pieces)
}

/// 行の中のオブジェクトの並び `strip` の、範囲全体を一つにしたまとまり。`grains` は範囲の文字のまとまり。
///
/// # 契約
/// - 拒む: 測っていないオブジェクトなら `End`
/// - 後: 幅はオブジェクトの幅 (字の間隔を含む)、上がりは基線、下がりは残りの高さ。折り返せるかは範囲の終わりの文字の折り返しを後ろの条件で
///   直したもの、空白の印は範囲の全てが空白のとき @test(sake::guests dwinline::the_default_host_matches_windows)
/// - 失敗: 何も変えない
fn object_piece(measured: &Measured, (strip, backward): (&Strip<'_>, bool), grains: &[Grain]) -> Result<Piece, End> {
    let item = measured.item(strip.object).ok_or(state("測っていない行の中のオブジェクト"))?;
    let [width, height, baseline, _] = item.metrics;
    let [width, height, baseline] = [width, height, baseline].map(f32::from_bits);
    let [leading, trailing, least] = strip.style.gaps;
    let last = grains.last().ok_or(state("行の中のオブジェクトの文字の無い範囲"))?;
    let (wraps, forced) = conditioned(last.wraps, item.conditions.get(1).copied().absent_default(Absent::PastEnd));
    let role = if grains.iter().all(|grain| grain.role == Role::Space) { Role::Space } else { Role::Plain };
    let length = grains.iter().fold(0_u16, |length, grain| length.saturating_add(grain.length));
    let cluster = Cluster { width: width.max(least) + leading + trailing, length, role, wraps, forced };
    let rise = Rise { ascent: baseline, descent: height - baseline };
    let shift = if backward { trailing } else { leading };
    Ok(Piece { cluster, rise, size: strip.style.size, look: strip.look, shift, point: grains.first().and_then(|grain| grain.points.first()).copied().absent_default(Absent::Empty), drawn: Vec::new(), object: strip.object })
}

/// 前のまとまりの後ろの折り返しを、後ろのオブジェクトの前の条件で直す。
///
/// # 契約
/// - 後: オブジェクトの前のまとまりだけが [`conditioned`] の折り返しになる @test(sake::guests dwinline::the_default_host_matches_windows)
/// - 変える: pieces
///
/// 篩型で絞らない: まとまりはどの並びでも (隣を見るだけ)
#[flux_rs::spec(fn(&mut [Piece], &Measured) -> Result<(), End>)]
fn preceded(pieces: &mut [Piece], measured: &Measured) -> Result<(), End> {
    for index in 1..pieces.len() {
        let object = pieces.get(index).map(|piece| piece.object).absent(Absent::PastEnd, 0);
        if object == 0 {
            continue;
        }
        let condition = measured.item(object).ok_or(state("測っていない行の中のオブジェクト"))?.conditions.first().copied().absent_default(Absent::Empty);
        if let Some(before) = pieces.get_mut(index.wrapping_sub(1)) {
            (before.cluster.wraps, before.cluster.forced) = conditioned(before.cluster.wraps, condition);
        }
    }
    Ok(())
}

/// レイアウト `layout` の文字のまとまりと、文字の無い行の書体の寸法。
///
/// # 契約
/// - 拒む: 書体のファイルが機械に無いか、書体の無い文字などの扱わない使い方なら `End`
/// - 後: 文字列の初めからの全てのまとまりと、終わりの書式の家族の寸法 @test(sake::guests dwlines::the_default_host_matches_windows) @test(sake::guests dwheight::the_default_host_matches_windows)
/// - 失敗: 何も変えない
pub(super) fn pieces(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, layout: &Layout) -> Result<(Vec<Piece>, Rise), End> {
    let gap = layout.format.spacing.gap != 1;
    let backward = layout.format.choices.get(Choice::Reading) == 1;
    let strips = strips(ctx, api, layout)?;
    let none = Measured::default();
    let measured_objects = layout.measured.as_ref().absent(Absent::Omitted, &none);
    let parts: Vec<usize> = strips.iter().map(|strip| strip.first).collect();
    let grains = grains(&layout.text, &parts);
    let (mut pieces, mut rest) = (Vec::new(), grains.as_slice());
    for strip in &strips {
        let (mut count, mut at) = (0_usize, strip.first);
        for grain in rest {
            if at >= strip.end {
                break;
            }
            at = at.saturating_add(usize::from(grain.length));
            count = count.saturating_add(1);
        }
        let (own, after) = rest.split_at_checked(count).absent(Absent::PastEnd, (rest, &[]));
        rest = after;
        if strip.object == 0 {
            let (rise, fit) = risen(ctx, api, layout.compatible, (strip.look, strip.style.size), gap)?;
            pieces.extend(joined(ctx, api, (strip, rise, backward), fit.as_ref(), own)?);
        } else {
            pieces.push(object_piece(measured_objects, (strip, backward), own)?);
        }
    }
    preceded(&mut pieces, measured_objects)?;
    let last = layout.styles.at(measured(layout.text.len())?).value;
    let (empty, _) = risen(ctx, api, layout.compatible, (base_of(ctx, api, layout.factory, last)?.1, last.size), gap)?;
    Ok((pieces, empty))
}
