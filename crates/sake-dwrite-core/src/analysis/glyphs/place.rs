//! IDWriteTextAnalyzer::GetGlyphPlacements。
//!
//! Windows 実機 (guest/dwglyphs.golden) に一致する: 送り幅は詰めた設計の送り幅を大きさに合わせ、幅を持たない印のグリフは 0。詰めたグリフと、
//! 後ろの記号を付けたグリフの単位は、後ろで組み替えを区切れる印を失う。

use sake_font::sysface::FontFile;
use sake_num::{Absent, OrAbsent as _};
use sake_shape::{Horizontal, Placed, Positioning, placed};
use sake_winapi::args::{Bool32, ComObject, DataLength, SingleBits};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::get::{script_of, units_of};
use super::rules::last_units;
use super::{Asked, E_INVALIDARG, S_OK, tag_of};
use crate::cases::DwriteCase;
use crate::faces::calls::{Glyphs, broken, file_of, known_glyph};
use crate::fonts::Look;
use crate::matching::BOLD;
use crate::shaping::{Edges, Em, Outline, text_points};

/// 組み替えで区切れる単位の印。
const BREAKS: u16 = 4;
/// 幅を持たないグリフの印。
const WIDTHLESS: u16 = 0x40;

fn refused(case: DwriteCase) -> Halt {
    Halt::Refused(case.into())
}

/// グリフの並びと、書体と大きさ。
#[derive(Clone, Copy)]
struct Set<'a> {
    file: &'a FontFile,
    face: usize,
    look: Look,
    size: f32,
}

impl Set<'_> {
    /// グリフ `glyph` を詰め幅 `kern` で送る幅。
    fn advance(self, glyph: u16, kern: i32) -> Result<f32, Halt> {
        let advances = &self.file.faces.get(self.face).ok_or_else(broken)?.advances;
        let width = *advances.get(usize::from(glyph)).or_else(|| advances.last()).ok_or_else(broken)?;
        let width = u16::try_from(i32::from(width).saturating_add(kern).clamp(0, i32::from(u16::MAX))).map_err(|_| broken())?;
        let [left, bottom, right, top] = self.file.ink(self.face, glyph).ok_or_else(broken)?;
        let em = Em { unit: self.look.row.metrics[0], bold: self.look.simulations() & BOLD != 0 };
        Ok(em.advance(width, self.size, Outline::of(Edges { left, bottom, right, top })))
    }

    /// 設計の単位のずれの、大きさに合わせた画素。
    fn scaled(self, design: i32) -> Result<f32, Halt> {
        let design = i16::try_from(design).map_err(|_| broken())?;
        Ok(f32::from(design) * self.size / f32::from(self.look.row.metrics[0]))
    }

    fn placed(self, tag: [u8; 4], glyphs: &[u16]) -> Result<Vec<Placed>, Halt> {
        let tables = Positioning { gpos: self.file.table(self.face, *b"GPOS"), gdef: self.file.table(self.face, *b"GDEF"), kern: self.file.table(self.face, *b"kern") };
        let metrics = Horizontal { hhea: self.file.table(self.face, *b"hhea"), hmtx: self.file.table(self.face, *b"hmtx") };
        placed(tables, metrics, tag, glyphs).ok_or_else(broken)
    }
}

/// 引数: 分析器、文章、まとまりの対応、単位の性質、単位の数、グリフの番号、グリフの性質、グリフの数、書体、大きさ、横向き、右から左、
/// 用字系、地域、活字の特徴、特徴の範囲の長さ、範囲の数、送り幅、ずれ。
pub type Args = (ComObject, Va, Va, Va, DataLength, Va, Va, DataLength, ComObject, SingleBits, Bool32, Bool32, Va, Va, Va, Va, DataLength, Va, Va);

/// 詰めたか記号を付けたグリフの単位から、後ろで区切れる印を落とした単位の性質。
///
/// # 契約
/// - 後: 落とすのは区切れる印だけで、並びの長さは変わらない @test(tests::a_positioned_glyph_cannot_be_broken_after)
#[must_use]
pub fn joined(units: &[u16], text: &[u32], composed: &[u16], positions: &[Placed]) -> Vec<u16> {
    let mut units = units.to_vec();
    for (number, last) in last_units(text, composed).iter().enumerate() {
        let kerned = positions.get(number).is_some_and(|placed| placed.kern != 0);
        let attached = number.checked_add(1).and_then(|next| positions.get(next)).is_some_and(|placed| placed.right != 0 || placed.up != 0);
        if (kerned || attached) && let Some(unit) = last.and_then(|at| units.get_mut(at)) {
            *unit &= !BREAKS;
        }
    }
    units
}

/// IDWriteTextAnalyzer::GetGlyphPlacements。
///
/// # Errors
/// 実体でないポインタ。横向き、活字の特徴、規則を測っていない用字系の書体が持つ文字、右から左の詰めか記号。読めない書体のファイル。読み
/// 書きできない並びは access violation。
///
/// # 契約
/// - 後: 文章か書体か用字系が NULL なら E_INVALIDARG。他はグリフの数の送り幅とずれを書き、単位の性質を直して S_OK @test(sake::guests dwglyphs::the_default_host_matches_windows)
pub fn get_glyph_placements(mut glyphs: Glyphs<'_>, args: Args) -> Result<Answer, Halt> {
    let (_, text, _, units, DataLength(length), indices, kinds, DataLength(count), face, SingleBits(size), sideways, rtl, script, _, features, _, DataLength(ranges), advances, offsets) = args;
    if text.get() == 0 || face.0 == 0 || script.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let look = glyphs.table.face(face).ok_or_else(|| refused(DwriteCase::NotObject))?;
    if sideways.0 != 0 {
        return Err(refused(DwriteCase::SidewaysGlyphs));
    }
    let script = script_of(&mut glyphs, Asked { script, features, ranges })?;
    let found: Vec<u16> = units_of(&mut glyphs, indices, count)?.into_iter().map(|glyph| known_glyph(glyph, look.row.glyphs)).collect();
    let traits = units_of(&mut glyphs, kinds, count)?;
    let text = text_points(&units_of(&mut glyphs, text, length)?);
    let described = units_of(&mut glyphs, units, length)?;
    let (file, number) = file_of(glyphs.files, look)?;
    let set = Set { file, face: number, look, size: f32::from_bits(size) };
    let tag = tag_of(script);
    if tag.is_none() && found.iter().zip(&traits).any(|(glyph, kind)| *glyph != 0 && kind & 0xF != 4) {
        return Err(refused(DwriteCase::GlyphScript));
    }
    let positions = set.placed(tag.absent(Absent::Omitted, *b"Latn"), &found)?;
    if rtl.0 != 0 && positions.iter().any(|placed| placed.kern != 0 || placed.right != 0 || placed.up != 0) {
        return Err(refused(DwriteCase::MirroredPositioning));
    }
    let (mut widths, mut shifts) = (Vec::new(), Vec::new());
    for ((glyph, kind), at) in found.iter().zip(&traits).zip(&positions) {
        let advance = if kind & WIDTHLESS != 0 { 0.0 } else { set.advance(*glyph, at.kern)? };
        widths.extend_from_slice(&advance.to_le_bytes());
        shifts.extend_from_slice(&set.scaled(at.right)?.to_le_bytes());
        shifts.extend_from_slice(&set.scaled(at.up)?.to_le_bytes());
    }
    let composed: Vec<u16> = traits.iter().map(|kind| kind >> 8).collect();
    let kept: Vec<u8> = joined(&described, &text, &composed, &positions).iter().flat_map(|unit| unit.to_le_bytes()).collect();
    glyphs.guest.write(advances, &widths)?;
    glyphs.guest.write(offsets, &shifts)?;
    glyphs.guest.write(units, &kept)?;
    Ok(Answer::new(S_OK))
}
