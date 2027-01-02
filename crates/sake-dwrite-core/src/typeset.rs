//! 文字のレイアウトの組み立て: 文字列を書体の並びに分け、グリフと送り幅を書体のファイルから求めて、文字のまとまりにする。
//!
//! 書体は、範囲の家族が文字を持てばその書体、無ければ [`covering`] の代わりの書体。改行・タブ・折り返せるハイフン・幅の無い空白は
//! 字を描かず、範囲の家族の書体に留まる (guest/dwlines.golden)。

use sake_font::sysface::FontFile;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::ComObject;
use sake_winapi::step::Halt;

use crate::cases::DwriteCase;
use crate::collections::rows;
use crate::factory::system::Asked;
use crate::fallback::covering::{Cover, Lookup, Spoken, Wish, covering, tongue_of};
use crate::fallback::{self, Fallbacks, Tongue};
use crate::fonts::{Collections, FamilyRow, Look, family_named};
use crate::format::Choice;
use crate::grains::{Grain, grains};
use crate::ink::is_bare;
use sake_kernel32_core::codepage::CodePage;
use crate::layout::measured::Measured;
use crate::layout::state::{Compatible, Layout, Style};
use crate::mapping::Table;
use crate::fonts::matched::first_match;
use crate::matching::Shape;
use crate::place::Rise;
pub use crate::shaping::{Drawn, text_points};
use crate::shaping::{Ahead, Gathered, ahead, gathered, grains_within, rise, spread, units_in};
use crate::wrap::Cluster;

/// 組むのに読むもの: オブジェクトの表と、機械の書体と規則。
pub struct Setting<'a> {
    /// オブジェクトの表。
    pub table: &'a dyn Table,
    /// 機械の代わりの書体の表。
    pub fallbacks: &'static Fallbacks,
    /// 利用者の地域の言語。
    pub user: Tongue,
    /// 機械の書体の集まり。
    pub machine: &'static Collections,
    /// 機械の書体のファイル。
    pub files: &'a [FontFile],
    /// 両端揃えの広げ方を決める機械の地域。
    pub page: CodePage,
}

fn refused(case: DwriteCase) -> Halt {
    Halt::Refused(case.into())
}

mod fit;
mod glyphs;
mod kerning;
mod objects;

use fit::Fit;
use glyphs::drawn;
use kerning::{Run, kern};
use objects::{object_piece, preceded};

/// 一つのまとまりと、その字。
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    /// 行分けの寸法 (字の間隔を含む幅)。
    pub cluster: Cluster,
    /// 書体の上がりと下がり。
    pub rise: Rise,
    /// 字の大きさ。
    pub size: f32,
    /// 書体。
    pub look: Look,
    /// 初めのグリフの、まとまりの左の端からのずれ (字の間隔と両端揃えの、前の縁の幅)。
    pub shift: f32,
    /// 初めの文字。
    pub point: u32,
    /// 描くグリフ。
    pub drawn: Vec<Drawn>,
    /// 行の中のオブジェクトか切り詰めの印 (字のまとまりは 0)。
    pub object: u32,
    /// 書体の詰める組の初めになれるグリフの並びに含まれる。
    pub paired: bool,
    /// 代わりの書体で書く: 書式の家族に無い字か、家族の名前が集まりに無い。
    pub stood: bool,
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
    /// 代わりの書体で書く (書式の家族に無い字か、家族の名前が集まりに無い)。
    stood: bool,
}

/// 書体 `look` の大きさ `size` の行の寸法と、GDI に合わせるなら送り幅の元。
///
/// # 契約
/// - 拒む: [`Fit::new`] と [`Fit::rise`] の `End`
/// - 後: 合わせないレイアウトは [`rise`]、合わせるレイアウトは画素に合わせた寸法 @test(sake::guests dwgdilay::the_default_host_matches_windows)
fn risen<'a>(setting: &Setting<'a>, compatible: Option<Compatible>, (look, size): (Look, f32), gap: bool) -> Result<(Rise, Option<Fit<'a>>), Halt> {
    let Some(compatible) = compatible else { return Ok((rise(look.row.metrics, size, gap), None)) };
    let fit = Fit::new(setting.files, compatible, look, size, gap)?;
    let [_, ascent, descent, ..] = look.row.metrics;
    Ok((fit.rise([ascent, descent])?, Some(fit)))
}

/// 集まりに無い名前の家族の代わりに Windows が行の寸法と既定の字に使う家族。
const STAND_IN: &str = "Segoe UI";

/// 範囲の書式の家族。
#[derive(Debug, Clone, Copy)]
struct Based {
    /// 字の書体を探す初めの家族。名前の家族が集まりに無ければ `None` (Windows の代わりの書体の表から選ぶ)。
    named: Option<&'static FamilyRow>,
    /// 頼まれた形に最も合う書体。名前の家族が無ければ [`STAND_IN`] のもの。
    look: Look,
}

/// 範囲の書式 `style` の家族と、頼まれた形に最も合う書体。
///
/// # 契約
/// - 拒む: 名前の家族も代わりの家族も無い集まりか、書体の無い家族なら `End`
/// - 後: 家族の行と書体 @test(sake::guests dwheight::the_default_host_matches_windows) @test(sake::guests dwabs::the_default_host_matches_windows)
fn base_of(setting: &Setting<'_>, factory: u32, style: &Style) -> Result<Based, Halt> {
    let (model, renewed) = if style.collection == 0 {
        (Asked::USUAL.model, setting.table.renewed(factory).ok_or_else(|| refused(DwriteCase::NotObject))?)
    } else {
        setting.table.collection(ComObject(style.collection)).ok_or_else(|| refused(DwriteCase::NotObject))?
    };
    let rows = rows(setting.machine, model, renewed);
    let found = |name: &[u16]| family_named(rows, name).and_then(|index| rows.get(index));
    let named = found(&style.family);
    let row = match named {
        Some(row) => row,
        None => found(&STAND_IN.encode_utf16().collect::<Vec<_>>()).ok_or_else(|| refused(DwriteCase::AbsentLayoutFamily))?,
    };
    let look = first_match(row, wanted(style)).ok_or_else(|| refused(DwriteCase::EmptyFamily))?;
    Ok(Based { named, look })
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
fn strips<'a>(setting: &Setting<'_>, layout: &'a Layout) -> Result<Vec<Strip<'a>>, Halt> {
    let mut strips: Vec<Strip<'a>> = Vec::new();
    for span in layout.styles.all() {
        let (mut at, end) = (wide(span.first)?, wide(span.end)?.min(layout.text.len()));
        if at >= end {
            break;
        }
        let style = span.value;
        let Based { named, look: base } = base_of(setting, layout.factory, style)?;
        if style.inline != 0 {
            strips.push(Strip { first: at, end, style, look: base, bare: false, object: style.inline, stood: named.is_none() });
            continue;
        }
        let start = strips.len();
        while let Some(found) = ahead(&layout.text, at..end) {
            let Ahead { point, next, stop, .. } = found;
            if is_bare(point) {
                strips.push(Strip { first: at, end: next, style, look: base, bare: true, object: 0, stood: named.is_none() });
                at = next;
                continue;
            }
            let text = layout.text.get(at..stop).absent_default(Absent::PastEnd).to_vec();
            let tongue = tongue_of(setting.user, style.locale.clone()).ok_or_else(|| refused(DwriteCase::StrangeSource))?;
            let wish = Wish { base: named, wanted: wanted(style), tongue: Some(Spoken { tongue, reach: text.len() }), length: text.len(), answers: &[text] };
            let lookup = Lookup { tables: setting.fallbacks, files: setting.files, rows: rows(setting.machine, Asked::USUAL.model, setting.table.renewed(layout.factory).ok_or_else(|| refused(DwriteCase::NotObject))?) };
            let (taken, look, stand) = match covering(lookup, wish) {
                Ok(Some((taken, Cover::Base(_, look)))) => (taken, look, false),
                Ok(Some((taken, Cover::Stand(_, look)))) => (taken, look, true),
                Ok(Some((_, Cover::Nothing(_))) | None) | Err(fallback::Halt::Text(_) | fallback::Halt::Locale) => return Err(refused(DwriteCase::UncoveredCharacter)),
                Err(fallback::Halt::Stop(halt)) => return Err(halt),
            };
            let reached = found.reached(taken);
            match strips.get_mut(start..).and_then(|strips| strips.last_mut()) {
                Some(before) if before.look == look && !before.bare && before.object == 0 => before.end = reached,
                Some(_) | None => strips.push(Strip { first: at, end: reached, style, look, bare: false, object: 0, stood: stand || named.is_none() }),
            }
            at = reached;
        }
    }
    Ok(strips)
}

/// 並び `strip` のまとまり。`grains` は並びの範囲の文字のまとまりで、組み替えたグリフと境が揃う所だけで分かれる。
///
/// # 契約
/// - 拒む: [`drawn`] の `End`
/// - 後: 字を描かない並びは幅 0。他は字の送り幅の和 (間隔の最小より小さければ最小) に前と後ろの間隔を足した幅。合字のまとまりの役目は初めの、折り返しの印は終わりのもの @test(sake::guests dwlines::the_default_host_matches_windows)
fn joined((strip, rise, backward): (&Strip<'_>, Rise, bool), run: &Run<'_>, grains: &[Grain]) -> Vec<Piece> {
    let size = strip.style.size;
    let counts: Vec<usize> = run.glyphs.iter().map(|(_, count)| *count).collect();
    let mut pieces: Vec<Piece> = Vec::new();
    for Gathered { grains: held, glyphs } in gathered(grains, &counts) {
        let held = grains.get(held).absent_default(Absent::PastEnd);
        let (Some(head), Some(last)) = (held.first(), held.last()) else { continue };
        let drawn = run.glyphs.get(glyphs).absent_default(Absent::PastEnd).iter().map(|(glyph, _)| *glyph).collect();
        let cluster = Cluster { width: 0.0, length: units_in(held), role: head.role, wraps: last.wraps, forced: false };
        pieces.push(Piece { cluster, rise, size, look: strip.look, shift: 0.0, point: head.points.first().copied().absent_default(Absent::Empty), drawn, object: 0, paired: run.paired, stood: strip.stood });
    }
    if !strip.bare {
        for piece in &mut pieces {
            let advance: f32 = piece.drawn.iter().map(|drawn| drawn.advance).sum();
            let spread = spread(advance, strip.style.gaps, backward);
            (piece.cluster.width, piece.shift) = (spread.width, spread.shift);
        }
    }
    pieces
}

/// レイアウト `layout` の文字のまとまりと、文字の無い行の書体の寸法。
///
/// # 契約
/// - 拒む: 書体のファイルが機械に無いか、書体の無い文字などの扱わない使い方なら `End`
/// - 後: 文字列の初めからの全てのまとまりと、終わりの書式の家族の寸法 @test(sake::guests dwlines::the_default_host_matches_windows) @test(sake::guests dwheight::the_default_host_matches_windows)
pub(crate) fn pieces(setting: &Setting<'_>, layout: &Layout) -> Result<(Vec<Piece>, Rise), Halt> {
    let gap = layout.format.spacing.gap != 1;
    let backward = layout.format.choices.get(Choice::Reading) == 1;
    let strips = strips(setting, layout)?;
    let none = Measured::default();
    let measured_objects = layout.measured.as_ref().absent(Absent::Omitted, &none);
    let parts: Vec<usize> = strips.iter().map(|strip| strip.first).collect();
    let grains = grains(&layout.text, &parts);
    let (mut runs, mut held, mut rest) = (Vec::new(), Vec::new(), grains.as_slice());
    for strip in &strips {
        let count = grains_within(rest, strip.first..strip.end);
        let (own, after) = rest.split_at_checked(count).absent(Absent::PastEnd, (rest, &[]));
        rest = after;
        let (rise, fit) = if strip.object == 0 { risen(setting, layout.compatible, (strip.look, strip.style.size), gap).map(|(rise, fit)| (Some(rise), fit))? } else { (None, None) };
        let glyphs = if strip.bare || strip.object != 0 { Vec::new() } else { drawn(setting.files, strip, fit.as_ref(), own)? };
        runs.push(Run { glyphs, fit, paired: false });
        held.push((rise, own));
    }
    kern(setting.files, &strips, &mut runs)?;
    let mut pieces = Vec::new();
    for ((strip, run), (rise, own)) in strips.iter().zip(&runs).zip(held) {
        match rise {
            Some(rise) => pieces.extend(joined((strip, rise, backward), run, own)),
            None => pieces.push(object_piece(measured_objects, (strip, backward), own)?),
        }
    }
    preceded(&mut pieces, measured_objects)?;
    let last = layout.styles.at(narrow(layout.text.len())?).value;
    let (empty, _) = risen(setting, layout.compatible, (base_of(setting, layout.factory, last)?.look, last.size), gap)?;
    Ok((pieces, empty))
}

/// 32 ビットの数を長さにする。
fn wide(value: u32) -> Result<usize, Halt> {
    usize::try_from(value).map_err(|_| refused(DwriteCase::LongString))
}

/// 長さを 32 ビットの数にする。
pub(crate) fn narrow(value: usize) -> Result<u32, Halt> {
    u32::try_from(value).map_err(|_| refused(DwriteCase::LongString))
}
