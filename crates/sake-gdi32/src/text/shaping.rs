//! usp10 (Uniscribe) に渡す、DC を離れて使う書体のグリフの番号と幅と行の高さ。
//!
//! usp10 は SCRIPT_CACHE に書体を写しておき、DC を渡されなくても答える。写しは論理フォント ([`Font`]) そのもの。

use sake::end::End;
use sake::run::CodePage;
use sake::win::api::unsupported;

use super::font::{Bound, Font};
use super::measured;
pub use super::tables::Reshaped;
pub use super::draw::Behind;
pub use super::draw::ext::{Frame, glyph_run};
pub use super::smooth::Smooth;
use super::widths::{Fonted, Shape, machine};
use crate::cases::Gdi32Case;
use crate::{Gdi, Hgdi, Life, Object};

impl Gdi {
    /// DC `dc` に選んだ論理フォント。
    ///
    /// # 契約
    /// - 拒む: DC でないか、生きたフォントでないか、文字の間隔を替えた DC なら `None`
    /// - 後: 論理フォントの写し @test(sake::guests uspshape::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self, u32) -> Option<Font>)]
    pub fn shaping_font(&self, dc: u32) -> Option<Font> {
        let state = self.dc_ref(Hgdi(dc))?;
        if state.attributes.extra != 0 {
            return None;
        }
        if let Object::Font(logical, Life::Live) = self.get(state.font.handle())? { Some(**logical) } else { None }
    }

    /// DC `dc` に選んだフォントの、今の字の作り方。
    ///
    /// # 契約
    /// - 拒む: DC でないか、生きたフォントでないか、測っていない品質や面の跡なら `None`
    /// - 後: 字を描くときの作り方 @test(sake::guests uspshape::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self, u32) -> Option<Smooth>)]
    pub fn shaping_smooth(&self, dc: u32) -> Option<Smooth> {
        self.smooth_of(dc).ok()
    }

    /// DC `dc` のフォントを、字の幅を測るのに使った。
    ///
    /// # 契約
    /// - 後: ClearType で使えば、他のフォントを選ぶまで ClearType のまま @test(sake::guests uspshape::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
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
            Bound::System(face) if face.choice != super::system::Choice::Shell => machine(self, api, face, logical),
            Bound::Memory(id) => self.registered(id).map(|ttf| Fonted::Memory(ttf, logical)).ok_or(unsupported(api, Gdi32Case::NonDefaultFont)),
            Bound::System(_) | Bound::Nothing | Bound::Raster => Err(unsupported(api, Gdi32Case::NonDefaultFont)),
        }
    }

    /// 書体 `font` の文字 `unit` のグリフの番号。
    ///
    /// # 契約
    /// - 拒む: [`Gdi::shaping_bound`] の拒むものなら `End`
    /// - 後: 書体の持つ文字ならその番号、持たなければ `None` @test(sake::guests uspshape::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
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
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, &Font, u16, Smooth) -> Result<[i32; 3], End>)]
    pub fn shaping_sides(&self, api: &'static str, font: &Font, glyph: u16, smooth: Smooth) -> Result<[i32; 3], End> {
        self.shaping_bound(api, font)?.glyph_values(api, glyph, (Shape::Sides, smooth))
    }

    /// 書体 `font` の持つグリフの数。
    ///
    /// # 契約
    /// - 拒む: [`Gdi::shaping_bound`] の拒むものなら `End`
    /// - 後: 書体の maxp のグリフの数 @test(sake::guests uspshape::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 数はどの値でも (書体の持つまま)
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
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, &Font, u16) -> Result<i32, End>)]
    pub fn shaping_width(&self, api: &'static str, font: &Font, unit: u16) -> Result<i32, End> {
        self.shaping_bound(api, font)?.own_width(api, u32::from(unit))
    }

    /// 書体 `font` の行の高さ。
    ///
    /// # 契約
    /// - 拒む: [`Gdi::shaping_bound`] と [`Fonted::height`] の拒むものなら `End`
    /// - 後: 文字の上と下の高さの和 @test(sake::guests uspshape::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 高さはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, &Font) -> Result<i32, End>)]
    pub fn shaping_height(&self, api: &'static str, font: &Font) -> Result<i32, End> {
        self.shaping_bound(api, font)?.height(api)
    }

    /// 論理フォント `font` の、測った SCRIPT_FONTPROPERTIES の cBytes の後の三語。
    ///
    /// # 契約
    /// - 拒む: コードページ `page` で測っていないフォントなら `None`
    /// - 後: 測ったフォントの三語 @test(sake::guests dxfont::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 論理フォントはどの値でも (表と比べるだけ)
    #[must_use]
    pub fn script_properties(&self, font: &Font, page: CodePage) -> Option<[u32; 3]> {
        measured::find(font, page).map(|row| row.properties)
    }
}
