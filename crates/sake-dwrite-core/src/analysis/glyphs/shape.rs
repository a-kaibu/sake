//! 文章と書体から、GetGlyphs の答える組み替えたグリフと、単位とグリフの性質を作る。

use sake_font::sysface::FontFile;
use sake_num::{Absent, OrAbsent as _};
use sake_shape::{Glyph, substituted};
use sake_winapi::step::Halt;

use super::rules::{Held, Traits, attaches, glyph_holding, glyph_word, mirrored, unit_words, white, widthless};
use crate::compositions::composed;
use crate::faces::calls::broken;
use crate::marks::is_mark;
use crate::shaping::{follow, text_points};
use crate::units::is_selector;

/// 空白のグリフになる字の代わりに引く字。
const SPACE: u32 = 0x20;

/// GetGlyphs の書く並び。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shaped {
    /// 単位ごとの、まとまりの初めのグリフの番号。
    pub clusters: Vec<u16>,
    /// 単位ごとの性質。
    pub units: Vec<u16>,
    /// グリフの番号。
    pub glyphs: Vec<u16>,
    /// グリフごとの性質。
    pub traits: Vec<u16>,
}

/// グリフに引く前の、文字ごとの並び。
struct Looked {
    /// 組み替える前のグリフ。
    glyphs: Vec<u16>,
    /// 前のグリフに入る文字の、入る先のグリフの番号に 1 を足したもの。
    followers: Vec<usize>,
}

/// 文章の文字 `points` を書体のグリフに引く。まとまりの記号を全て合成できれば合成した字のグリフを引き、残りの記号と異体字の選択は前の
/// グリフに入る。
fn looked(file: &FontFile, face: usize, points: &[u32], rtl: bool) -> Result<Looked, Halt> {
    let mut made = Looked { glyphs: Vec::new(), followers: Vec::new() };
    let starts: Vec<usize> = points.iter().enumerate().filter(|(at, point)| *at == 0 || !attaches(**point)).map(|(at, _)| at).collect();
    for (number, start) in starts.iter().enumerate() {
        let end = *starts.get(number.saturating_add(1)).absent(Absent::PastEnd, &points.len());
        let cluster = points.get(*start..end).absent_default(Absent::PastEnd);
        let whole = composed(cluster).and_then(|made| file.glyph(face, made)).filter(|glyph| *glyph != 0);
        for (at, point) in cluster.iter().enumerate() {
            if !made.glyphs.is_empty() && (is_selector(*point) || whole.is_some() && at > 0) {
                made.followers.push(made.glyphs.len());
            } else if let Some(glyph) = whole {
                made.glyphs.push(glyph);
            } else {
                let point = if widthless(*point) { SPACE } else if rtl { mirrored(*point) } else { *point };
                made.glyphs.push(file.glyph(face, point).ok_or_else(broken)?);
            }
        }
    }
    Ok(made)
}

/// 組み替えたグリフごとの持つ文字。
fn held(run: &[Glyph]) -> Vec<Held> {
    let mut first = 0_usize;
    run.iter()
        .map(|glyph| {
            let held = Held { first, count: glyph.points };
            first = first.saturating_add(glyph.points);
            held
        })
        .collect()
}

/// グリフごとの性質と、文字ごとにグリフの持つ最後の文字か。
struct Described {
    /// グリフの性質の語。
    traits: Vec<u16>,
    /// 文字ごとに、グリフの持つ最後の文字か。
    last: Vec<bool>,
    /// 文字ごとの、まとまりの初めのグリフの番号。
    glyph: Vec<usize>,
}

fn described(file: &FontFile, face: usize, points: &[u32], run: &[Glyph], held: &[Held]) -> Result<Described, Halt> {
    let mut glyph = Vec::with_capacity(points.len());
    let mut current = 0_usize;
    for (at, point) in points.iter().enumerate() {
        if at == 0 || !attaches(*point) {
            current = glyph_holding(held, at);
        }
        glyph.push(current);
    }
    let marks = file.table(face, *b"GDEF");
    let mut described = Described { traits: Vec::with_capacity(run.len()), last: vec![false; points.len()], glyph };
    for (number, (Glyph { glyph: id, .. }, Held { first, count })) in run.iter().zip(held).enumerate() {
        let own = points.get(*first..first.saturating_add(*count)).absent_default(Absent::PastEnd);
        if let Some(last) = count.checked_sub(1).and_then(|offset| described.last.get_mut(first.saturating_add(offset))) {
            *last = true;
        }
        let mark = match marks {
            Some(table) => is_mark(table, *id).ok_or_else(broken)?,
            None => false,
        };
        let head = *own.first().absent(Absent::Empty, &SPACE);
        let starts = described.glyph.get(*first) == Some(&number) && (*first == 0 || !attaches(head));
        let counted = own.iter().filter(|point| !is_selector(**point)).count();
        let composed = u16::try_from(counted).map_err(|_| broken())?;
        described.traits.push(glyph_word(Traits { starts, widthless: widthless(head), mark, white: white(head), composed }));
    }
    Ok(described)
}

/// 書体 `file` の `face` 番目の書体で組んだ、文章 `text`。`rtl` は右から左の並び。
///
/// # 契約
/// - 拒む: 読めない書体のファイルと、[`substituted`] の組み立てられない並び
/// - 後: 単位の数の `clusters` と `units`、グリフの数の `glyphs` と `traits` @test(sake::guests dwglyphs::the_default_host_matches_windows)
pub fn shaped(file: &FontFile, face: usize, text: &[u16], rtl: bool) -> Result<Shaped, Halt> {
    let points = text_points(text);
    let Looked { glyphs, followers } = looked(file, face, &points, rtl)?;
    let mut run = match file.table(face, *b"GSUB") {
        Some(table) => substituted(table, file.table(face, *b"GDEF"), &glyphs).ok_or_else(broken)?,
        None => glyphs.iter().map(|glyph| Glyph { glyph: *glyph, points: 1 }).collect(),
    };
    follow(run.iter_mut().map(|glyph| &mut glyph.points), &followers);
    let held = held(&run);
    let Described { traits, last, glyph } = described(file, face, &points, &run, &held)?;
    let mut clusters = Vec::with_capacity(text.len());
    for (point, glyph) in points.iter().zip(&glyph) {
        let glyph = u16::try_from(*glyph).map_err(|_| broken())?;
        clusters.push(glyph);
        if *point > 0xFFFF {
            clusters.push(glyph);
        }
    }
    Ok(Shaped { clusters, units: unit_words(&points, &last), glyphs: run.iter().map(|glyph| glyph.glyph).collect(), traits })
}
