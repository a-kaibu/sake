//! usp10 (Uniscribe) に渡す、DC を離れて使う書体のグリフの番号と幅と行の高さ。
//!
//! usp10 は SCRIPT_CACHE に書体を写しておき、DC を渡されなくても答える。写しは論理フォント ([`Font`]) そのもの。

use sake_font::sysface::{Kerning, kerning_at};
use sake_num::{Absent, OrAbsent as _};
use sake_font::ttf::glyph_of;
use sake_shape::{Em, Positioning, kerned};
use sake_winapi::step::Halt;

use crate::advances::Shape;
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::fonted::{Fonted, machine};
use crate::lettering::{Lettering, refused};
use crate::logfont::{Bound, Font};
use crate::smooth::Smooth;
use crate::typeface::system::{Choice, Sized};

#[cfg(test)]
mod tests;

/// グリフの並び `glyphs` の詰め幅。GPOS が無く kern の表のある書体、`exact` でないのに詰める組のある並び、読めない表は `None`。
fn added(tables: Kerning<'_>, em: Em, exact: bool, glyphs: &[u16]) -> Option<Vec<i32>> {
    let Some(gpos) = tables.gpos else {
        return (!tables.pairs).then(|| vec![0; glyphs.len()]);
    };
    let found = kerned(Positioning { gpos: Some(gpos), gdef: tables.gdef, kern: None }, em, glyphs)?;
    (exact || found.iter().all(|add| *add == 0)).then_some(found)
}

/// 機械の書体の詰め幅。
///
/// # 契約
/// - 拒む: [`added`] の拒むものは `None`
/// - 後: 書体の大きさに合わせた [`sake_shape::kerned`] の数 @test(a_machine_face_kerns_each_glyph) @test(sake::guests uspshape::the_default_host_matches_windows)
#[must_use]
pub fn machine_kerns(found: &Sized<'_>, glyphs: &[u16]) -> Option<Vec<i32>> {
    added(found.file.kerning(found.face)?, Em { pixels: found.size.tall, units: found.face.upm }, found.size.wide == found.size.tall, glyphs)
}

/// DC `dc` に選んだ論理フォント。
///
/// # 契約
/// - 拒む: DC でないか、生きたフォントでないか、文字の間隔を替えた DC なら `None`
/// - 後: 論理フォントの写し @test(only_a_bound_font_is_shaped) @test(sake::guests uspshape::the_default_host_matches_windows)
#[must_use]
pub fn font(fonts: &dyn Lettering, dc: u32) -> Option<Font> {
    let state = fonts.state(Hgdi(dc))?;
    if state.attributes.extra() != 0 {
        return None;
    }
    fonts.font(state.font.handle()).copied()
}

/// 論理フォント `logical` の結んだフォント。
///
/// # 契約
/// - 拒む: 結んだフォントの無い論理フォント、点の文字の書体、手放したメモリのフォント、寸法と表が別の書体の機械のフォント
/// - 後: フォントと大きさ @test(sake::guests uspshape::the_default_host_matches_windows)
fn bound<'a>(fonts: &'a dyn Lettering, logical: &'a Font) -> Result<Fonted<'a>, Halt> {
    match logical.bound {
        Bound::System(face) if face.choice != Choice::Shell => machine(fonts.files(), face, logical),
        Bound::Memory(id) => fonts.registered(id).map(|held| Fonted::Memory(&held.ttf, logical)).ok_or(refused(Gdi32Case::NonDefaultFont)),
        Bound::System(_) | Bound::Nothing | Bound::Raster => Err(refused(Gdi32Case::NonDefaultFont)),
    }
}

/// 書体 `logical` の文字 `unit` のグリフの番号。
///
/// # 契約
/// - 拒む: [`bound`] の拒むもの
/// - 後: 書体の持つ文字ならその番号、持たなければ `None` @test(only_a_bound_font_is_shaped) @test(sake::guests uspshape::the_default_host_matches_windows)
pub fn glyph(fonts: &dyn Lettering, logical: &Font, unit: u16) -> Result<Option<u16>, Halt> {
    let code = u32::from(unit);
    Ok(match bound(fonts, logical)? {
        Fonted::Memory(face, _) => Some(glyph_of(face, code)).filter(|glyph| *glyph != 0),
        Fonted::Machine(found, _) => found.glyph(code).ok(),
        Fonted::Raster(_) | Fonted::Stock => None,
    })
}

/// 書体 `logical` のグリフ `glyph` の、前の隙間・字の幅・後ろの隙間。
///
/// # 契約
/// - 拒む: [`bound`] と [`Fonted::glyph_values`] の拒むもの
/// - 後: 字を `smooth` で描く DC の GetCharABCWidthsI と同じ三つの幅 @test(only_a_bound_font_is_shaped) @test(sake::guests uspshape::the_default_host_matches_windows)
pub fn sides(fonts: &dyn Lettering, logical: &Font, glyph: u16, smooth: Smooth) -> Result<[i32; 3], Halt> {
    bound(fonts, logical)?.glyph_values(glyph, (Shape::Sides, smooth))
}

/// 書体 `logical` のグリフの並び `glyphs` で、ScriptPlace がグリフごとの進みへ足す詰め幅 (画素)。
///
/// メモリのフォントの詰め幅は実機で測っていないので、詰める組のある並びは断る。
///
/// # 契約
/// - 拒む: [`bound`] の拒むもの、GPOS が無く kern の表のある書体、詰める組のあるメモリのフォントと横の大きさを替えた書体、読めない表
/// - 後: [`sake_shape::kerned`] の数。GPOS も kern の表も無ければ全て 0 @test(only_a_bound_font_is_shaped) @test(sake::guests uspshape::the_default_host_matches_windows)
pub fn kerns(fonts: &dyn Lettering, logical: &Font, glyphs: &[u16]) -> Result<Vec<i32>, Halt> {
    let unmeasured = || refused(Gdi32Case::UnmeasuredKerning);
    let (tables, em, exact) = match bound(fonts, logical)? {
        Fonted::Machine(found, _) => return machine_kerns(&found, glyphs).ok_or_else(unmeasured),
        Fonted::Memory(face, _) => {
            let tables = match logical.bound {
                Bound::Memory(id) => fonts.registered(id).and_then(|registered| kerning_at(&registered.bytes, 0)),
                Bound::System(_) | Bound::Nothing | Bound::Raster => None,
            };
            (tables.ok_or_else(unmeasured)?, Em { pixels: u32::from(face.upm), units: face.upm }, false)
        }
        Fonted::Raster(_) | Fonted::Stock => return Err(refused(Gdi32Case::NonDefaultFont)),
    };
    added(tables, em, exact, glyphs).ok_or_else(unmeasured)
}

/// DrawText が字の組を詰める書体の家族 (guest/facepick.golden)。
const KERNED: [&str; 7] = ["Segoe UI", "Verdana", "Times New Roman", "Segoe UI Light", "Segoe UI Semilight", "Segoe UI Semibold", "Segoe UI Black"];

/// DC `dc` の書体で、DrawText が文字の並び `letters` の字ごとの送り幅へ足す詰め幅 (画素)。字と同じ数。
///
/// Windows 実機 (CI、guest/kernpair.golden) の DrawTextW は、Segoe UI と Verdana の字の組に GPOS の kern の値を一組ずつ画素に丸めて
/// 足し (ScriptPlace と同じ [`machine_kerns`])、Tahoma・Microsoft Sans Serif・MS Shell Dlg・Courier New には足さない。
/// GetTextExtentPoint32W と TextOutW は詰めない。
///
/// # 契約
/// - 拒む: Latin-1 の外の字を含む組に詰め幅のある並びと、読めない表は UnmeasuredKerning
/// - 後: [`KERNED`] の書体は太さと斜体に依らず選んだ面の [`machine_kerns`] の数、他の書体は全て 0 @test(a_dc_without_a_font_is_not_kerned) @test(sake::guests facepick::the_default_host_matches_windows) @test(sake::guests kernpair::the_default_host_matches_windows)
pub fn drawn_kerns(fonts: &dyn Lettering, dc: u32, letters: &[u16]) -> Result<Vec<i32>, Halt> {
    let unkerned = vec![0; letters.len()];
    let Some(logical) = font(fonts, dc) else { return Ok(unkerned) };
    let Bound::System(face) = logical.bound else { return Ok(unkerned) };
    if face.choice == Choice::Shell {
        return Ok(unkerned);
    }
    let Fonted::Machine(found, _) = machine(fonts.files(), face, &logical)? else { return Ok(unkerned) };
    let named = |name: &str| found.face.english.iter().copied().eq(name.encode_utf16());
    if !KERNED.into_iter().any(named) {
        return Ok(unkerned);
    }
    // 面に無い字は詰めの組にならないので、グリフ 0 を置く。
    let glyphs: Vec<u16> = letters.iter().map(|&unit| found.face.glyph_of(u32::from(unit)).absent(Absent::NotFound, 0)).collect();
    let added = machine_kerns(&found, &glyphs).ok_or_else(|| refused(Gdi32Case::UnmeasuredKerning))?;
    let unmeasured = letters.windows(2).zip(&added).any(|(pair, &add)| add != 0 && pair.iter().any(|&unit| unit > 0xFF));
    if unmeasured { Err(refused(Gdi32Case::UnmeasuredKerning)) } else { Ok(added) }
}

/// 書体 `logical` の持つグリフの数。
///
/// # 契約
/// - 拒む: [`bound`] の拒むもの
/// - 後: 書体の maxp のグリフの数 @test(only_a_bound_font_is_shaped) @test(sake::guests uspshape::the_default_host_matches_windows)
pub fn count(fonts: &dyn Lettering, logical: &Font) -> Result<u16, Halt> {
    match bound(fonts, logical)? {
        Fonted::Memory(face, _) => Ok(face.num_glyphs),
        Fonted::Machine(found, _) => Ok(found.face.glyph_count),
        Fonted::Raster(_) | Fonted::Stock => Err(refused(Gdi32Case::NonDefaultFont)),
    }
}

/// 書体 `logical` の文字 `unit` の送り幅。
///
/// # 契約
/// - 拒む: [`bound`] と [`Fonted::own_width`] の拒むもの
/// - 後: 書体の持つ文字の送り幅 @test(only_a_bound_font_is_shaped) @test(sake::guests uspshape::the_default_host_matches_windows)
pub fn width(fonts: &dyn Lettering, logical: &Font, unit: u16) -> Result<i32, Halt> {
    bound(fonts, logical)?.own_width(u32::from(unit))
}

/// 書体 `logical` の行の高さ。
///
/// # 契約
/// - 拒む: [`bound`] と [`Fonted::height`] の拒むもの
/// - 後: 文字の上と下の高さの和 @test(only_a_bound_font_is_shaped) @test(sake::guests uspshape::the_default_host_matches_windows)
pub fn height(fonts: &dyn Lettering, logical: &Font) -> Result<i32, Halt> {
    bound(fonts, logical)?.height()
}
