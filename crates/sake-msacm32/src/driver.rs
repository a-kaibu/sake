//! 音の圧縮の駆動部: 表、ハンドル、探す順、列挙、開くことと閉じること。
//!
//! 駆動部は Windows に初めから入っている六つで、説明と形式は Windows 実機 (guest/dxsound.golden) の記録から build/acm.rs が作る表。
//! 実機の最後のエラー: msacm32.dll の中にある PCM の変換は変えない。別のファイルにある他の五つは、説明を聞く・開く・形式を聞く・
//! 閉じる度に 0 にする。列挙が終わると 0 になる。

mod calls;
use self::calls::{acm_get_version, acm_driver_enum, acm_driver_id, acm_driver_open, acm_driver_close};
pub(super) use self::calls::{listed, returned};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::Msacm32;
use sake_msacm32_core::host::{Block, Object, Offset};
use sake::end::End;
use sake::guest::Va;
use sake::win::env::abi::{self, Guest};
use sake::win::api::{Api, api};
use crate::cases::Msacm32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

#[cfg(kani)]
mod proofs;

/// 駆動部を答える関数。
pub static APIS: [Api; 5] = [
    api!(Msacm32, "acmDriverClose", acm_driver_close),
    api!(Msacm32, "acmDriverEnum", acm_driver_enum),
    api!(Msacm32, "acmDriverID", acm_driver_id),
    api!(Msacm32, "acmDriverOpen", acm_driver_open, loads Unmeasured),
    api!(Msacm32, "acmGetVersion", acm_get_version),
];

/// MMSYSERR_NOERROR。
pub(super) const NOERROR: u32 = 0;
/// MMSYSERR_INVALHANDLE。
pub(super) const INVALHANDLE: u32 = 5;
/// MMSYSERR_INVALPARAM。
pub(super) const INVALPARAM: u32 = 11;
/// ACMERR_NOTPOSSIBLE。
pub(super) const NOTPOSSIBLE: u32 = 512;
/// MMSYSERR_INVALFLAG。
pub(super) const INVALFLAG: u32 = 10;
/// MMSYSERR_NODRIVER。
pub(super) const NODRIVER: u32 = 6;
/// MMSYSERR_NOTSUPPORTED。
pub(super) const NOTSUPPORTED: u32 = 8;
/// acmDriverEnum の旗: ACM_DRIVERENUMF_NOLOCAL と ACM_DRIVERENUMF_DISABLED。
const ENUM_NO_LOCAL: u32 = 0x4000_0000;
const ENUM_DISABLED: u32 = 0x8000_0000;
/// fdwSupport の ACMDRIVERDETAILS_SUPPORTF_CODEC (別のファイルの駆動部)。
pub(super) const SUPPORT_CODEC: u32 = 1;

/// 一つの駆動部。
#[derive(Debug)]
pub(super) struct AcmDriver {
    /// ACMDRIVERDETAILSA の、cbStruct の後ろから cFilterTags までの語。
    pub(super) words: [u32; 8],
    /// 絵を持つか。
    pub(super) icon: bool,
    /// szShortName・szLongName・szCopyright・szLicensing・szFeatures (0 を含まない)。
    pub(super) texts: [&'static [u8]; 5],
    /// 形式の種類ごとの、dwFormatTag から cStandardFormats までの語と szFormatTag (0 を含まない)。
    pub(super) tags: &'static [([u32; 4], &'static [u8])],
}

include!(concat!(env!("OUT_DIR"), "/acm_table.rs"));

impl AcmDriver {
    /// fdwSupport。
    ///
    /// # 契約
    /// - 後: 説明の fdwSupport の語 @test(sake::guests dxsound::the_default_host_matches_windows)
    pub(super) const fn support(&self) -> u32 {
        let [_, _, _, _, _, support, _, _] = self.words;
        support
    }

    /// 別のファイルの駆動部か。
    ///
    /// # 契約
    /// - 後: fdwSupport に ACMDRIVERDETAILS_SUPPORTF_CODEC があれば真 @test(sake::guests dxsound::the_default_host_matches_windows)
    pub(super) const fn is_codec(&self) -> bool {
        self.support() & SUPPORT_CODEC != 0
    }

    /// 形式 `tag` を扱うか。
    ///
    /// # 契約
    /// - 後: 形式の種類のどれかなら真 @test(sake::guests acmadmin::the_default_host_matches_windows)
    pub(super) fn handles(&self, tag: u16) -> bool {
        self.tags.iter().any(|([known, ..], _)| *known == u32::from(tag))
    }

    /// 種類 `tag` (決めなければどれでも) の形式の最も大きいバイト数。
    ///
    /// # 契約
    /// - 拒む: その種類を扱わなければ `None`
    /// - 後: cbFormatSize の最も大きいもの @test(sake::guests acmedge::the_default_host_matches_windows)
    pub(super) fn size(&self, tag: Option<u32>) -> Option<u32> {
        // 合う形式を探してから畳むと、畳み始める位置が `tag` で変わり、証明の式が百倍になる (上限のメモリを超える)。
        self.tags.iter().map(|([known, size, ..], _)| tag.is_none_or(|tag| *known == tag).then_some(*size)).max().flatten()
    }

    /// 扱う形式の最も大きいバイト数。
    ///
    /// # 契約
    /// - 後: cbFormatSize の最も大きいもの @test(sake::guests acmadmin::the_default_host_matches_windows)
    pub(super) fn largest(&self) -> u32 {
        self.size(None).absent(Absent::Empty, 0)
    }
}

/// [`DRIVERS`] の中の駆動部の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub(super) struct Place(u32);

impl Place {
    /// この番号の駆動部。
    ///
    /// # 契約
    /// - 拒む: 表の外の番号なら `None`
    /// - 後: 表の駆動部 @test(sake::guests acmadmin::the_default_host_matches_windows)
    pub(super) fn driver(self) -> Option<&'static AcmDriver> {
        DRIVERS.get(usize::try_from(self.0).ok()?)
    }

    /// Windows に入っている駆動部の数。
    ///
    /// # 契約
    /// - 後: 表の行の数 @test(sake::guests acmadmin::the_default_host_matches_windows)
    pub(super) fn count() -> u32 {
        every().iter().map(|(place, _)| place.priority()).max().absent_default(Absent::Empty)
    }

    /// Windows に入っている駆動部のどれかが形式 `tag` を扱うか。
    ///
    /// # 契約
    /// - 後: 形式の種類のどれかなら真 @test(sake::guests acmadmin::the_default_host_matches_windows)
    pub(super) fn handled(tag: u32) -> bool {
        Place::largest(Some(tag)).is_some()
    }

    /// Windows に入っている駆動部の、種類 `tag` (決めなければどれでも) の形式の最も大きいバイト数。
    ///
    /// # 契約
    /// - 拒む: その種類を扱う駆動部が無ければ `None`
    /// - 後: cbFormatSize の最も大きいもの @test(sake::guests acmedge::the_default_host_matches_windows)
    pub(super) fn largest(tag: Option<u32>) -> Option<u32> {
        DRIVERS.iter().map(|driver| driver.size(tag)).max().flatten()
    }

    /// 優先の順位。
    ///
    /// # 契約
    /// - 後: 列挙の順に 1 から @test(sake::guests acmadmin::the_default_host_matches_windows)
    pub(super) const fn priority(self) -> u32 {
        self.0.saturating_add(1)
    }
}

/// 全ての駆動部と番号。
///
/// # 契約
/// - 後: 列挙の順 @test(sake::guests dxsound::the_default_host_matches_windows)
pub(super) fn every() -> Vec<(Place, &'static AcmDriver)> {
    (0u32..).zip(&DRIVERS).map(|(at, driver)| (Place(at), driver)).collect()
}

/// 形式を探すときの、全ての駆動部と番号。
///
/// # 契約
/// - 後: PCM の変換が初めで、他は列挙の順 @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows)
pub(super) fn searched() -> Vec<(Place, &'static AcmDriver)> {
    let (mut first, rest): (Vec<_>, Vec<_>) = every().into_iter().partition(|(_, driver)| !driver.is_codec());
    first.extend(rest);
    first
}

impl Place {
    /// HACMDRIVERID `id` の駆動部。
    ///
    /// # 契約
    /// - 拒む: NULL か、違う種類のハンドルか、渡していない値なら `None`
    /// - 後: その駆動部の番号 @test(sake::guests acmedge::the_default_host_matches_windows)
    pub(super) fn listed(id: u32) -> Option<Place> {
        let place = Place(Object::Driver.ordinal(id)?);
        place.driver().map(|_| place)
    }
}

impl Msacm32 {
    /// 開いている HACMDRIVER `handle` の駆動部。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `None`
    /// - 後: 表の駆動部 @test(sake::guests acmadmin::the_default_host_matches_windows)
    pub(super) fn opened(&self, handle: u32) -> Option<&'static AcmDriver> {
        self.open.get(&handle).and_then(|place| place.driver())
    }

    /// 説明を聞ける HACMDRIVERID か HACMDRIVER `handle` の駆動部。
    ///
    /// # 契約
    /// - 拒む: 渡していないか閉じたハンドルなら `None`
    /// - 後: 表の駆動部 @test(sake::guests acmedge::the_default_host_matches_windows)
    pub(super) fn named(&self, handle: u32) -> Option<&'static AcmDriver> {
        Place::listed(handle).and_then(Place::driver).or_else(|| self.opened(handle))
    }

    /// HACMDRIVERID か HACMDRIVER か HACMSTREAM `object` の駆動部。
    ///
    /// # 契約
    /// - 拒む: 渡していないか閉じたハンドルなら `None`
    /// - 後: 流れは変換している駆動部 @test(sake::guests acmadmin::the_default_host_matches_windows)
    fn behind(&self, object: u32) -> Option<Place> {
        let open = self.open.get(&object).copied();
        Place::listed(object).or(open).or_else(|| self.streams.get(&object).map(super::stream::Stream::place))
    }
}

/// 駆動部 `driver` を使うと最後のエラーが 0 になるなら、0 にする。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 別のファイルの駆動部なら最後のエラーは 0、PCM の変換なら変わらない @test(sake::guests acmadmin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &AcmDriver) -> Result<(), End>)]
pub(super) fn touch(ctx: &mut Ctx<'_, '_, Msacm32>, driver: &AcmDriver) -> Result<(), End> {
    if driver.is_codec() {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(())
}

/// 駆動部の一覧を使う。初めて使うときに実機は駆動部のファイルを読むので、最後のエラーが 0 になる。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 初めてなら最後のエラーは 0、二度目からは何も変えない @test(sake::guests acmadmin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>) -> Result<(), End>)]
pub(super) fn load(ctx: &mut Ctx<'_, '_, Msacm32>) -> Result<(), End> {
    if !std::mem::replace(&mut ctx.dll_mut().loaded, true) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(())
}

/// `addr` の `at` バイト目に語を書く。
///
/// # 契約
/// - 拒む: 書けなければ `api` の `End`
/// - 後: 小さい端の順の語 @test(sake::guests acmstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32, u32, u32) -> Result<(), End>)]
pub(super) fn put(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, addr: u32, at: u32, word: u32) -> Result<(), End> {
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(Block(addr).field(Offset(at))), &word.to_le_bytes()).or_unsupported(api, Msacm32Case::UnwritableOut)
}
