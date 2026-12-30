//! Windows に初めから入っている音の圧縮の駆動部: 表、番号、探す順。表は Windows 実機 (guest/dxsound.golden) の記録から build.rs が作る。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use crate::host::Object;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// fdwSupport の ACMDRIVERDETAILS_SUPPORTF_CODEC (別のファイルの駆動部)。
pub const SUPPORT_CODEC: u32 = 1;

/// 一つの駆動部。
#[derive(Debug)]
pub struct AcmDriver {
    /// ACMDRIVERDETAILSA の、cbStruct の後ろから cFilterTags までの語。
    pub words: [u32; 8],
    /// 絵を持つか。
    pub icon: bool,
    /// szShortName・szLongName・szCopyright・szLicensing・szFeatures (0 を含まない)。
    pub texts: [&'static [u8]; 5],
    /// 形式の種類ごとの、dwFormatTag から cStandardFormats までの語と szFormatTag (0 を含まない)。
    pub tags: &'static [([u32; 4], &'static [u8])],
}

include!(concat!(env!("OUT_DIR"), "/acm_table.rs"));

impl AcmDriver {
    /// fdwSupport。
    ///
    /// # 契約
    /// - 後: 説明の fdwSupport の語 @test(prop_the_table_answers_by_place) @test(sake::guests dxsound::the_default_host_matches_windows)
    #[must_use]
    pub const fn support(&self) -> u32 {
        let [_, _, _, _, _, support, _, _] = self.words;
        support
    }

    /// 別のファイルの駆動部か。
    ///
    /// # 契約
    /// - 後: fdwSupport に ACMDRIVERDETAILS_SUPPORTF_CODEC があれば真 @test(prop_the_table_answers_by_place) @test(sake::guests dxsound::the_default_host_matches_windows)
    #[must_use]
    pub const fn is_codec(&self) -> bool {
        self.support() & SUPPORT_CODEC != 0
    }

    /// 形式 `tag` を扱うか。
    ///
    /// # 契約
    /// - 後: 形式の種類のどれかなら真 @test(prop_the_table_answers_by_place) @test(sake::guests acmadmin::the_default_host_matches_windows)
    #[must_use]
    pub fn handles(&self, tag: u16) -> bool {
        self.tags.iter().any(|([known, ..], _)| *known == u32::from(tag))
    }

    /// 種類 `tag` (決めなければどれでも) の形式の最も大きいバイト数。
    ///
    /// # 契約
    /// - 拒む: その種類を扱わなければ `None`
    /// - 後: cbFormatSize の最も大きいもの @test(prop_the_table_answers_by_place) @test(sake::guests acmedge::the_default_host_matches_windows)
    #[must_use]
    pub fn size(&self, tag: Option<u32>) -> Option<u32> {
        // 合う形式を探してから畳むと、畳み始める位置が `tag` で変わり、証明の式が百倍になる (上限のメモリを超える)。
        self.tags.iter().map(|([known, size, ..], _)| tag.is_none_or(|tag| *known == tag).then_some(*size)).max().flatten()
    }

    /// 扱う形式の最も大きいバイト数。
    ///
    /// # 契約
    /// - 後: cbFormatSize の最も大きいもの @test(prop_the_table_answers_by_place) @test(sake::guests acmadmin::the_default_host_matches_windows)
    #[must_use]
    pub fn largest(&self) -> u32 {
        self.size(None).absent(Absent::Empty, 0)
    }
}

/// [`DRIVERS`] の中の駆動部の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct Place(pub u32);

impl Place {
    /// この番号の駆動部。
    ///
    /// # 契約
    /// - 拒む: 表の外の番号なら `None`
    /// - 後: 表の駆動部 @test(prop_the_table_answers_by_place) @test(sake::guests acmadmin::the_default_host_matches_windows)
    #[must_use]
    pub fn driver(self) -> Option<&'static AcmDriver> {
        DRIVERS.get(usize::try_from(self.0).ok()?)
    }

    /// Windows に入っている駆動部の数。
    ///
    /// # 契約
    /// - 後: 表の行の数 @test(prop_the_table_answers_by_place) @test(sake::guests acmadmin::the_default_host_matches_windows)
    #[must_use]
    pub fn count() -> u32 {
        every().iter().map(|(place, _)| place.priority()).max().absent_default(Absent::Empty)
    }

    /// Windows に入っている駆動部のどれかが形式 `tag` を扱うか。
    ///
    /// # 契約
    /// - 後: 形式の種類のどれかなら真 @test(prop_the_table_answers_by_place) @test(sake::guests acmadmin::the_default_host_matches_windows)
    #[must_use]
    pub fn handled(tag: u32) -> bool {
        Place::largest(Some(tag)).is_some()
    }

    /// Windows に入っている駆動部の、種類 `tag` (決めなければどれでも) の形式の最も大きいバイト数。
    ///
    /// # 契約
    /// - 拒む: その種類を扱う駆動部が無ければ `None`
    /// - 後: cbFormatSize の最も大きいもの @test(prop_the_table_answers_by_place) @test(sake::guests acmedge::the_default_host_matches_windows)
    #[must_use]
    pub fn largest(tag: Option<u32>) -> Option<u32> {
        DRIVERS.iter().map(|driver| driver.size(tag)).max().flatten()
    }

    /// 優先の順位。
    ///
    /// # 契約
    /// - 後: 列挙の順に 1 から @test(prop_the_table_answers_by_place) @test(sake::guests acmadmin::the_default_host_matches_windows)
    #[must_use]
    pub const fn priority(self) -> u32 {
        self.0.saturating_add(1)
    }
}

/// 全ての駆動部と番号。
///
/// # 契約
/// - 後: 列挙の順 @test(prop_the_table_answers_by_place) @test(sake::guests dxsound::the_default_host_matches_windows)
#[must_use]
pub fn every() -> Vec<(Place, &'static AcmDriver)> {
    (0u32..).zip(&DRIVERS).map(|(at, driver)| (Place(at), driver)).collect()
}

/// 形式を探すときの、全ての駆動部と番号。
///
/// # 契約
/// - 後: PCM の変換が初めで、他は列挙の順 @test(prop_the_table_answers_by_place) @test(sake::guests acmadmin::the_default_host_matches_windows) @test(prop_the_table_answers_by_place) @test(sake::guests acmedge::the_default_host_matches_windows)
#[must_use]
pub fn searched() -> Vec<(Place, &'static AcmDriver)> {
    let (mut first, rest): (Vec<_>, Vec<_>) = every().into_iter().partition(|(_, driver)| !driver.is_codec());
    first.extend(rest);
    first
}

impl Place {
    /// HACMDRIVERID `id` の駆動部。
    ///
    /// # 契約
    /// - 拒む: NULL か、違う種類のハンドルか、渡していない値なら `None`
    /// - 後: その駆動部の番号 @test(prop_the_table_answers_by_place) @test(sake::guests acmedge::the_default_host_matches_windows)
    #[must_use]
    pub fn listed(id: u32) -> Option<Place> {
        let place = Place(Object::Driver.ordinal(id)?);
        place.driver().map(|_| place)
    }
}
