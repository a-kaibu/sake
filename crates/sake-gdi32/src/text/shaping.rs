//! usp10 (Uniscribe) に渡す、DC を離れて使う書体のグリフの番号と幅と行の高さ。
//!
//! usp10 は SCRIPT_CACHE に書体を写しておき、DC を渡されなくても答える。写しは論理フォント ([`Font`]) そのもの。

use sake::end::End;
use sake::run::CodePage;
use sake::win::api::unsupported;
use sake_font::sysface::{Kerning, kerning_at};
use sake_shape::{Em, Positioning, kerned};

use super::font::{Bound, Font};
use super::{measured, system};
pub use super::tables::Reshaped;
pub use super::draw::Behind;
pub use super::draw::ext::{Frame, glyph_run};
pub use super::smooth::Smooth;
use sake_gdi32_core::advances::Shape;
use sake_gdi32_core::fonted::{Fonted, machine};
use sake::win::step::ended;
use crate::cases::Gdi32Case;
use crate::{Gdi, Hgdi, Life, Object};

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
/// - 後: 書体の大きさに合わせた [`sake_shape::kerned`] の数 @test(sake::guests uspshape::the_default_host_matches_windows)
pub(super) fn machine_kerns(found: &system::Sized<'_>, glyphs: &[u16]) -> Option<Vec<i32>> {
    added(found.file.kerning(found.face)?, Em { pixels: found.size.tall, units: found.face.upm }, found.size.wide == found.size.tall, glyphs)
}

impl Gdi {
    /// DC `dc` に選んだ論理フォント。
    ///
    /// # 契約
    /// - 拒む: DC でないか、生きたフォントでないか、文字の間隔を替えた DC なら `None`
    /// - 後: 論理フォントの写し @test(sake::guests uspshape::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(&Self, u32) -> Option<Font>)]
    pub fn shaping_font(&self, dc: u32) -> Option<Font> {
        let state = self.dc_ref(Hgdi(dc))?;
        if state.attributes.extra() != 0 {
            return None;
        }
        if let Object::Font(logical, Life::Live) = self.get(state.font.handle())? { Some(**logical) } else { None }
    }

    /// DC `dc` に選んだフォントの、今の字の作り方。
    ///
    /// # 契約
    /// - 拒む: DC でないか、生きたフォントでないか、測っていない品質や面の跡なら `None`
    /// - 後: 字を描くときの作り方 @test(sake::guests uspshape::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(&Self, u32) -> Option<Smooth>)]
    pub fn shaping_smooth(&self, dc: u32) -> Option<Smooth> {
        self.smooth_of(dc).ok()
    }

    /// DC `dc` のフォントを、字の幅を測るのに使った。
    ///
    /// # 契約
    /// - 後: ClearType で使えば、他のフォントを選ぶまで ClearType のまま @test(sake::guests uspshape::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32))]
    pub fn shaping_used(&mut self, dc: u32) {
        self.font_used(dc);
    }

    /// 論理フォント `logical` の結んだフォント。
    ///
    /// # 契約
    /// - 拒む: 結んだフォントの無い論理フォント、点の文字の書体、手放したメモリのフォント、寸法と表が別の書体の機械のフォントなら `End`
    /// - 後: フォントと大きさ @test(sake::guests uspshape::the_default_host_matches_windows)
    fn shaping_bound<'a>(&'a self, api: &'static str, logical: &'a Font) -> Result<Fonted<'a>, End> {
        match logical.bound {
            Bound::System(face) if face.choice != super::system::Choice::Shell => machine(&self.system, face, logical).map_err(|halt| ended(api, halt)),
            Bound::Memory(id) => self.registered(id).map(|ttf| Fonted::Memory(ttf, logical)).ok_or(unsupported(api, Gdi32Case::NonDefaultFont)),
            Bound::System(_) | Bound::Nothing | Bound::Raster => Err(unsupported(api, Gdi32Case::NonDefaultFont)),
        }
    }

    /// 書体 `font` の文字 `unit` のグリフの番号。
    ///
    /// # 契約
    /// - 拒む: [`Gdi::shaping_bound`] の拒むものなら `End`
    /// - 後: 書体の持つ文字ならその番号、持たなければ `None` @test(sake::guests uspshape::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &str, &Font, u16) -> Result<Option<u16>, End>)]
    pub fn shaping_glyph(&self, api: &'static str, font: &Font, unit: u16) -> Result<Option<u16>, End> {
        let code = u32::from(unit);
        Ok(match self.shaping_bound(api, font)? {
            Fonted::Memory(face, _) => Some(super::ttf::glyph_of(face, code)).filter(|glyph| *glyph != 0),
            Fonted::Machine(found, _) => found.glyph(code).ok(),
            Fonted::Raster(_) | Fonted::Stock => None,
        })
    }

    /// 書体 `font` のグリフ `glyph` の、前の隙間・字の幅・後ろの隙間。
    ///
    /// # 契約
    /// - 拒む: [`Gdi::shaping_bound`] と [`Fonted::glyph_values`] の拒むものなら `End`
    /// - 後: 字を `smooth` で描く DC の GetCharABCWidthsI と同じ三つの幅 @test(sake::guests uspshape::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &str, &Font, u16, Smooth) -> Result<[i32; 3], End>)]
    pub fn shaping_sides(&self, api: &'static str, font: &Font, glyph: u16, smooth: Smooth) -> Result<[i32; 3], End> {
        self.shaping_bound(api, font)?.glyph_values(glyph, (Shape::Sides, smooth)).map_err(|halt| ended(api, halt))
    }

    /// 書体 `font` のグリフの並び `glyphs` で、ScriptPlace がグリフごとの進みへ足す詰め幅 (画素)。
    ///
    /// メモリのフォントの詰め幅は実機で測っていないので、詰める組のある並びは断る。
    ///
    /// # 契約
    /// - 拒む: [`Gdi::shaping_bound`] の拒むもの、GPOS が無く kern の表のある書体、詰める組のあるメモリのフォントと横の大きさを替えた書体、読めない表なら `End`
    /// - 後: [`sake_shape::kerned`] の数。GPOS も kern の表も無ければ全て 0 @test(sake::guests uspshape::the_default_host_matches_windows)
    pub fn shaping_kerns(&self, api: &'static str, font: &Font, glyphs: &[u16]) -> Result<Vec<i32>, End> {
        let unmeasured = || unsupported(api, Gdi32Case::UnmeasuredKerning);
        let (tables, em, exact) = match self.shaping_bound(api, font)? {
            Fonted::Machine(found, _) => return machine_kerns(&found, glyphs).ok_or_else(unmeasured),
            Fonted::Memory(face, _) => {
                let tables = match font.bound {
                    Bound::Memory(id) => self.registry.get(id).and_then(|registered| kerning_at(&registered.bytes, 0)),
                    Bound::System(_) | Bound::Nothing | Bound::Raster => None,
                };
                (tables.ok_or_else(unmeasured)?, Em { pixels: u32::from(face.upm), units: face.upm }, false)
            }
            Fonted::Raster(_) | Fonted::Stock => return Err(unsupported(api, Gdi32Case::NonDefaultFont)),
        };
        added(tables, em, exact, glyphs).ok_or_else(unmeasured)
    }

    /// 書体 `font` の持つグリフの数。
    ///
    /// # 契約
    /// - 拒む: [`Gdi::shaping_bound`] の拒むものなら `End`
    /// - 後: 書体の maxp のグリフの数 @test(sake::guests uspshape::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &str, &Font) -> Result<u16, End>)]
    pub fn shaping_count(&self, api: &'static str, font: &Font) -> Result<u16, End> {
        match self.shaping_bound(api, font)? {
            Fonted::Memory(face, _) => Ok(face.num_glyphs),
            Fonted::Machine(found, _) => Ok(found.face.glyph_count),
            Fonted::Raster(_) | Fonted::Stock => Err(unsupported(api, Gdi32Case::NonDefaultFont)),
        }
    }

    /// 書体 `font` の文字 `unit` の送り幅。
    ///
    /// # 契約
    /// - 拒む: [`Gdi::shaping_bound`] と [`Fonted::own_width`] の拒むものなら `End`
    /// - 後: 書体の持つ文字の送り幅 @test(sake::guests uspshape::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &str, &Font, u16) -> Result<i32, End>)]
    pub fn shaping_width(&self, api: &'static str, font: &Font, unit: u16) -> Result<i32, End> {
        self.shaping_bound(api, font)?.own_width(u32::from(unit)).map_err(|halt| ended(api, halt))
    }

    /// 書体 `font` の行の高さ。
    ///
    /// # 契約
    /// - 拒む: [`Gdi::shaping_bound`] と [`Fonted::height`] の拒むものなら `End`
    /// - 後: 文字の上と下の高さの和 @test(sake::guests uspshape::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &str, &Font) -> Result<i32, End>)]
    pub fn shaping_height(&self, api: &'static str, font: &Font) -> Result<i32, End> {
        self.shaping_bound(api, font)?.height().map_err(|halt| ended(api, halt))
    }

    /// 論理フォント `font` の、測った SCRIPT_FONTPROPERTIES の cBytes の後の三語。
    ///
    /// # 契約
    /// - 拒む: コードページ `page` で測っていないフォントなら `None`
    /// - 後: 測ったフォントの三語 @test(sake::guests dxfont::the_default_host_matches_windows)
    #[must_use]
    pub fn script_properties(&self, font: &Font, page: CodePage) -> Option<[u32; 3]> {
        measured::find(font, page).map(|row| row.properties)
    }
}
