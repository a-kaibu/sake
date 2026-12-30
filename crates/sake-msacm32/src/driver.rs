//! 音の圧縮の駆動部: 表、ハンドル、探す順、列挙、開くことと閉じること。
//!
//! 駆動部は Windows に初めから入っている六つで、説明と形式は Windows 実機 (guest/dxsound.golden) の記録から build/acm.rs が作る表。
//! 実機の最後のエラー: msacm32.dll の中にある PCM の変換は変えない。別のファイルにある他の五つは、説明を聞く・開く・形式を聞く・
//! 閉じる度に 0 にする。列挙が終わると 0 になる。

mod calls;
use self::calls::{acm_get_version, acm_driver_enum, acm_driver_id, acm_driver_open, acm_driver_close};
pub(super) use self::calls::{listed, returned};
use super::Msacm32;
pub(super) use sake_msacm32_core::builtin::{AcmDriver, Place, SUPPORT_CODEC, VERSION, every, searched};
use sake_msacm32_core::host::{Block, Offset};
use sake::end::End;
use sake::guest::Va;
use sake::win::env::abi::{self, Guest};
use sake::win::api::{Api, api};
use sake_msacm32_core::cases::Msacm32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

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
