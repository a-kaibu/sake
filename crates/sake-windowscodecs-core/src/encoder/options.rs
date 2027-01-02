//! 絵の設定の IPropertyBag2 が持つ性質と、書いた値、Initialize で読み取る設定。
//!
//! 全て Windows 実機 (guest/wicencbag.golden) で測った。並ぶ性質は入れ物ごとに決まり、書いた値は範囲を調べずに覚える。
//! 範囲は絵の Initialize で調べる。

use sake_image::jpeg_write::{Custom, Quality, Sampling};
use sake_image::Turn;
use sake_image::png_write::{Filter, Filtering, Scan};
use sake_save::Save;
use crate::refusal::Refusal;

use super::Container;

mod table;
mod written;
#[cfg(test)]
mod tests;

pub use table::{Holds, Property};
pub use written::{Array, Written};

/// 絵の設定の入れ物の中身。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Bag {
    /// 作ったエンコーダーの入れ物の形式。
    pub container: Container,
    /// 書いた値 (性質の並びの順)。
    written: Vec<Option<Written>>,
}

/// Initialize で読み取る設定。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Settings {
    /// JPEG の画質。
    pub quality: Quality,
    /// JPEG の色差の間引き。
    pub sampling: Sampling,
    /// JPEG の JFIF の区切りを書かないか。
    pub bare: bool,
    /// WriteSource で絵を回して裏返す向き。何も変えないなら `None`。
    pub turn: Option<Turn>,
    /// 32bppBGRA の BMP を V5 の見出しにするか。
    pub v5: bool,
    /// PNG の行のフィルター。
    pub filter: Filtering,
    /// PNG の行を並べる順。
    pub scan: Scan,
}

/// VARIANT_TRUE。
const TRUE: u32 = 0xFFFF;

impl Bag {
    /// 形式 `container` のエンコーダーの、何も書いていない入れ物。
    ///
    /// # 契約
    /// - 後: 性質の数だけの書いていない値 @test(a_written_value_is_read_back)
    #[must_use]
    pub fn new(container: Container) -> Self {
        Bag { container, written: table::properties(container).iter().map(|_| None).collect() }
    }

    /// 並ぶ性質。
    ///
    /// # 契約
    /// - 後: 入れ物の形式の性質 @test(a_written_value_is_read_back)
    #[must_use]
    pub const fn properties(&self) -> &'static [Property] {
        table::properties(self.container)
    }

    /// 名前 `name` の性質の番号。大文字と小文字は区別する。
    fn found(&self, name: &[u16]) -> Result<(usize, &'static Property), Refusal> {
        self.properties().iter().enumerate().find(|(_, property)| property.name.encode_utf16().eq(name.iter().copied())).ok_or(Refusal::Failed)
    }

    /// 名前 `name` の性質の VARIANT の種類と中身。書いていない性質は、既定の値を持つものだけが種類を持つ。
    ///
    /// # Errors
    ///
    /// 知らない名前は E_FAIL。
    ///
    /// # 契約
    /// - 後: 書いた値か既定の値 @test(a_written_value_is_read_back)
    pub fn read(&self, name: &[u16]) -> Result<(u16, Written), Refusal> {
        let (number, property) = self.found(name)?;
        Ok(match self.written.get(number) {
            Some(Some(written)) => (property.holds.kind(), written.clone()),
            _ => (property.holds.unset_kind(), Written::Value(0)),
        })
    }

    /// 名前 `name` の性質に種類 `kind` の VARIANT を書くときの、値の形。
    ///
    /// # Errors
    ///
    /// 知らない名前は E_FAIL、違う種類は PROPERTYUNEXPECTEDTYPE。
    ///
    /// # 契約
    /// - 後: 性質の表の形 @test(a_written_value_is_read_back)
    pub fn expects(&self, name: &[u16], kind: u16) -> Result<Holds, Refusal> {
        let (_, property) = self.found(name)?;
        if kind == property.holds.kind() { Ok(property.holds) } else { Err(Refusal::PropertyType) }
    }

    /// 名前 `name` の性質に `written` を覚える。一つの値は性質の幅に縮める。
    ///
    /// # Errors
    ///
    /// 知らない名前は E_FAIL で、何も変えない。
    ///
    /// # 契約
    /// - 後: 書いた値を覚える @test(a_written_value_is_read_back)
    pub fn write(&mut self, name: &[u16], written: Written) -> Result<(), Refusal> {
        let (number, property) = self.found(name)?;
        let kept = match written {
            Written::Value(value) => Written::Value(property.holds.kept(value)),
            Written::Array(array) => Written::Array(array),
        };
        if let Some(slot) = self.written.get_mut(number) {
            *slot = Some(kept);
        }
        Ok(())
    }

    /// 名前 `name` に書いたもの。
    fn slot(&self, name: &str) -> Option<&Written> {
        let number = self.properties().iter().position(|property| property.name == name)?;
        self.written.get(number)?.as_ref()
    }

    /// 名前 `name` に書いた値。
    fn written_of(&self, name: &str) -> Option<u32> {
        self.slot(name).and_then(Written::value)
    }

    /// NULL でない配列を持つか。持つ入れ物の Initialize は、写すときに最後のエラーを 0 にする。
    ///
    /// # 契約
    /// - 後: 配列を書いた時だけ真 @test(written_tables_are_checked_at_initialize)
    #[must_use]
    pub fn holds_arrays(&self) -> bool {
        self.written.iter().any(|written| matches!(written, Some(Written::Array(Some(_)))))
    }

    /// 書いた量子化の表とハフマン表。
    ///
    /// # Errors
    ///
    /// [`written::custom`] の拒むもの。
    ///
    /// # 契約
    /// - 後: 量子化の表は、画質を書いたときだけ縮める @test(written_tables_are_checked_at_initialize)
    pub fn tables(&self) -> Result<Custom, Refusal> {
        let quality = self.written_of(table::IMAGE_QUALITY).and_then(|bits| Quality::from_fraction(f32::from_bits(bits)));
        let slots = |[quant, dc, ac]: [&str; 3]| written::Slots { quant: self.slot(quant), dc: self.slot(dc), ac: self.slot(ac) };
        written::custom(slots(table::LUMA), slots(table::CHROMA), quality)
    }

    /// 名前 `name` の真偽の値。書いていなければ偽、VARIANT_TRUE と VARIANT_FALSE のほかは `None`。
    fn flag(&self, name: &str) -> Option<bool> {
        match self.written_of(name) {
            None | Some(0) => Some(false),
            Some(TRUE) => Some(true),
            Some(_) => None,
        }
    }

    /// 書いた値から、絵の設定を読み取る。
    ///
    /// # Errors
    ///
    /// 範囲の外の画質と FilterOption、VARIANT_TRUE でも偽でもない真偽の値は VALUEOUTOFRANGE、範囲の外の間引きは E_INVALIDARG。
    ///
    /// # 契約
    /// - 後: 書いていない性質は既定の設定 @test(settings_follow_the_written_values)
    pub fn settings(&self) -> Result<Settings, Refusal> {
        let mut settings = Settings::default();
        if let Some(bits) = self.written_of(table::IMAGE_QUALITY) {
            let Some(quality) = Quality::from_fraction(f32::from_bits(bits)) else { return Err(Refusal::ValueOutOfRange) };
            settings.quality = quality;
        }
        settings.sampling = match self.written_of(table::SUBSAMPLING) {
            None | Some(0 | 1) => Sampling::Quarter,
            Some(2) => Sampling::HalfWidth,
            Some(3) => Sampling::Full,
            Some(4) => Sampling::HalfHeight,
            Some(_) => return Err(Refusal::InvalidArgument),
        };
        let (Some(bare), Some(v5), Some(interlace)) = (self.flag(table::SUPPRESS_APP0), self.flag(table::V5_HEADER), self.flag(table::INTERLACE)) else {
            return Err(Refusal::ValueOutOfRange);
        };
        (settings.bare, settings.v5) = (bare, v5);
        settings.turn = self.written_of(table::TRANSFORM).map(Turn::of_options).filter(|turn| !turn.keeps());
        settings.scan = if interlace { Scan::Adam7 } else { Scan::Progressive };
        settings.filter = match self.written_of(table::FILTER) {
            None | Some(0) => Filtering::Adaptive,
            Some(1) => Filtering::Fixed(Filter::None),
            Some(2) => Filtering::Fixed(Filter::Sub),
            Some(3) => Filtering::Fixed(Filter::Up),
            Some(4) => Filtering::Fixed(Filter::Average),
            Some(5) => Filtering::Fixed(Filter::Paeth),
            Some(6) => Filtering::Every,
            Some(_) => return Err(Refusal::ValueOutOfRange),
        };
        Ok(settings)
    }
}
