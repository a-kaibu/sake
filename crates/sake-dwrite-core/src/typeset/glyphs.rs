//! 一つの書体の並びの、組み替えたグリフと送り幅。

use sake_font::sysface::FontFile;
use sake_num::{Absent, OrAbsent as _};
use sake_shape::{Glyph, substituted};
use sake_winapi::step::Halt;

use super::fit::Fit;
use super::{Strip, refused};
use crate::cases::DwriteCase;
use crate::compositions::composed;
use crate::faces::calls::file_of;
use crate::grains::{Grain, NON_JOINER};
use crate::marks::is_mark;
use crate::matching::BOLD;
use crate::shaping::{Drawn, Edges, Em, Outline, follow};
use crate::units::is_selector;

/// 並び `strip` の文字のまとまり `grains` の、組み替えたグリフと送り幅。`usize` は元の文字の数。
///
/// # 契約
/// - 拒む: 機械に無いか読めない書体のファイル、用字系の決まる文字の無い段落の、書体が結合する記号とするグリフ、[`substituted`] の組み立てられない並びなら `End`
/// - 後: 記号を全て合成できる字は合成した字のグリフ、異体字の選択は前のグリフに入る。ZWJ は幅 0 の空白のグリフ。書体が結合する記号とするグリフは幅 0。太く模倣した書体の送り幅は em の 1/50 の単位だけ広い @test(sake::guests dwlines::the_default_host_matches_windows)
pub(super) fn drawn(files: &[FontFile], strip: &Strip<'_>, fit: Option<&Fit<'_>>, grains: &[Grain]) -> Result<Vec<(Drawn, usize)>, Halt> {
    const SPACE: u32 = 0x20;
    let broken = || refused(DwriteCase::BrokenFontFile);
    let (file, face) = file_of(files, strip.look)?;
    let (mut glyphs, mut followers) = (Vec::new(), Vec::new());
    let mut points = Vec::new();
    for grain in grains {
        let whole = composed(&grain.points).and_then(|made| file.glyph(face, made)).filter(|glyph| *glyph != 0);
        for (at, point) in grain.points.iter().enumerate() {
            points.push((*point, grain.settled));
            let follows = is_selector(*point) || whole.is_some() && at > 0;
            if follows && glyphs.is_empty() {
                return Err(refused(DwriteCase::UncoveredCharacter));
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
    follow(run.iter_mut().map(|glyph| &mut glyph.points), &followers);
    let [unit, ..] = strip.look.row.metrics;
    let em = Em { unit, bold: strip.look.simulations() & BOLD != 0 };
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
            return Err(refused(DwriteCase::UnsettledMark));
        }
        // 横の送り幅だけを読む (設計の寸法 `extent` は縦の表を求め、Segoe UI には無い)。
        let advances = &file.faces.get(face).ok_or_else(broken)?.advances;
        let width = *advances.get(usize::from(glyph)).or_else(|| advances.last()).ok_or_else(broken)?;
        let advance = match fit {
            _ if marks || first == Some(NON_JOINER) || first == Some(0x200D) && glyph == joiner => 0.0,
            Some(fit) => fit.advance(glyph, width)?,
            None => em.advance(width, strip.style.size, Outline::of(edges(file, face, glyph).ok_or_else(broken)?)),
        };
        made.push((Drawn { glyph, advance }, count));
    }
    Ok(made)
}

/// グリフの輪郭の箱。読めないグリフは `None`。
fn edges(file: &FontFile, face: usize, glyph: u16) -> Option<Edges> {
    let [left, bottom, right, top] = file.ink(face, glyph)?;
    Some(Edges { left, bottom, right, top })
}
