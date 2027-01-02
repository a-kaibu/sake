//! DirectSoundCreate と DirectSoundCreate8。
//!
//! 実機: 出力先 NULL は E_INVALIDARG、集約は CLASS_E_NOAGGREGATION。二度作ると別のオブジェクト (dsound.golden の same-object=0)。
//! IDirectSound8 と IDirectSound の照会は同じポインタ、IUnknown は別のポインタ (dsound8.golden)。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use crate::cases::DsoundCase;
use crate::com::{Face, Lifecycle};
use crate::device::{Devices, names_device};
use crate::object::{Stage, Version};
use crate::result::{CLASS_E_NOAGGREGATION, DS_OK, DSERR_NODRIVER, E_INVALIDARG};

/// 装置の区画を作った後の一手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Creating {
    /// 版。
    pub version: Version,
    /// 番地を書く先。
    pub out: WordOut,
}

/// 版 `version` の装置を作り始める。
///
/// # Errors
///
/// 読めない GUID なら拒む。
///
/// # 契約
/// - 後: 出力先 NULL は E_INVALIDARG、集約は CLASS_E_NOAGGREGATION、音を出す装置を指さない GUID は出力先に触れずに DSERR_NODRIVER と最後のエラー 0 @test(prop_a_created_device_is_ready) @test(sake::guests dsguid::the_default_host_matches_windows)
fn start(mut view: Devices<'_>, version: Version, (guid, out, outer): (Va, WordOut, ComObject)) -> Result<Step<Lifecycle, Creating>, Halt> {
    if out.at().get() == 0 {
        return Ok(Step::Done(Answer::new(E_INVALIDARG)));
    }
    if outer.0 != 0 {
        return Ok(Step::Done(Answer::new(CLASS_E_NOAGGREGATION)));
    }
    if !names_device(&mut view.guest, guid)? {
        return Ok(Step::Done(Answer::fail(WinError::SUCCESS, DSERR_NODRIVER)));
    }
    let face = match version {
        Version::Seven => Face::Device7,
        Version::Eight => Face::Device8,
    };
    Ok(Step::Ask(Lifecycle::New(face), Creating { version, out }))
}

/// 作った区画に装置を置き、番地を出力先に書く。
fn finish(mut view: Devices<'_>, Creating { version, out }: Creating, address: u32) -> Result<Step<Lifecycle, Creating>, Halt> {
    view.objects.insert(address, super::fresh_device(version, Stage::Ready));
    refuse_fault(view.guest.write(out.at(), &out.encoded(address)), DsoundCase::UnwritableOut)?;
    Ok(Step::Done(Answer::fail(WinError::SUCCESS, DS_OK)))
}

/// `DirectSoundCreate` (`EIGHT` が偽) と `DirectSoundCreate8` (真)。
///
/// # 契約
/// - 後: 版の新しい装置を書いて DS_OK と最後のエラー 0 @test(prop_a_created_device_is_ready) @test(sake::dsound dsound::the_dsound_scenario_matches_windows) @test(sake::guests dsound8::the_default_host_matches_windows)
pub struct DirectSoundCreate<const EIGHT: bool>;

/// DirectSoundCreate。
pub type Create = DirectSoundCreate<false>;
/// DirectSoundCreate8。
pub type Create8 = DirectSoundCreate<true>;

impl<const EIGHT: bool> Operation for DirectSoundCreate<EIGHT> {
    type Args = (Va, WordOut, ComObject);
    type State<'a> = Devices<'a>;
    type Ask = Lifecycle;
    type Next = Creating;

    fn start(view: Devices<'_>, args: Self::Args) -> Result<Step<Lifecycle, Creating>, Halt> {
        start(view, if EIGHT { Version::Eight } else { Version::Seven }, args)
    }

    fn resume(view: Devices<'_>, next: Creating, address: u32) -> Result<Step<Lifecycle, Creating>, Halt> {
        finish(view, next, address)
    }
}
