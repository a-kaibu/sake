//! IDirectSound の、オブジェクトを作らない方法 (協調レベル・能力・Compact・スピーカーの構成・証明・Initialize)。
//! Initialize の他は、Initialize を済ませた装置だけが受ける ([`ready_device`])。CoCreateInstance で作った装置は
//! 済ませるまで拒む (Windows 実機 guest/comdsound.golden)。

use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, Hwnd, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::cases::DsoundCase;
use crate::endpoint;
use crate::object::{Kind, Object, Stage};
use crate::result::{DS_OK, DSERR_ALREADYINITIALIZED, DSERR_NODRIVER, DSERR_UNINITIALIZED, E_INVALIDARG};
use crate::state::Device;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// GetSpeakerConfig の、実機のこの環境の値。
const SPEAKER_CONFIG: u32 = 0x0014_0004;

/// 装置の方法が借りる状態。
pub struct Devices<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// COM の区画の番地からオブジェクトへ。
    pub objects: &'a mut BTreeMap<u32, Object>,
}

/// 扱わない使い方の失敗。
fn refused(case: DsoundCase) -> Halt {
    Halt::Refused(case.into())
}

/// 装置のオブジェクトの番地 — IUnknown の facade なら本体に辿る (集約の内側)。
fn resolve(objects: &BTreeMap<u32, Object>, this: u32) -> Result<u32, Halt> {
    match objects.get(&this).map(|object| &object.kind) {
        Some(Kind::DeviceUnknown { device, .. }) => Ok(*device),
        Some(Kind::Device(_) | Kind::Buffer(_) | Kind::BufferUnknown { .. } | Kind::Notify { .. } | Kind::NotifyUnknown { .. }) => Ok(this),
        None => Err(refused(DsoundCase::NotDirectSoundObject)),
    }
}

/// 番地 `target` の装置。
fn device(objects: &mut BTreeMap<u32, Object>, target: u32) -> Result<&mut Device, Halt> {
    match objects.get_mut(&target).map(|object| &mut object.kind) {
        Some(Kind::Device(device)) => Ok(device),
        Some(Kind::DeviceUnknown { .. } | Kind::Buffer(_) | Kind::BufferUnknown { .. } | Kind::Notify { .. } | Kind::NotifyUnknown { .. }) => Err(refused(DsoundCase::NotDevice)),
        None => Err(refused(DsoundCase::NotDirectSoundObject)),
    }
}

/// Initialize を済ませた装置の番地。IDirectSound の方法は、IUnknown の三つと Initialize の他はこれで装置を引く。
///
/// # Errors
///
/// DirectSound のオブジェクトでないか、装置でなければ拒む。
///
/// # 契約
/// - 後: 済ませた装置 (IUnknown の facade なら本体) の番地。済ませていなければ `Err(DSERR_UNINITIALIZED)` を方法の答えとして返す @test(prop_a_fresh_device_refuses_until_initialized) @test(sake::guests comdsound::the_default_host_matches_windows)
pub fn ready_device(objects: &mut BTreeMap<u32, Object>, this: u32) -> Result<Result<u32, u32>, Halt> {
    let target = resolve(objects, this)?;
    Ok(match before_initialize(device(objects, target)?.stage) {
        Some(answer) => Err(answer),
        None => Ok(target),
    })
}

/// 段 `stage` の装置の、Initialize を要る方法の答え (要ることをしてよければ `None`)。
///
/// # 契約
/// - 後: 作ったままなら DSERR_UNINITIALIZED、済ませていれば `None` @kani(dsound_stage)
const fn before_initialize(stage: Stage) -> Option<u32> {
    match stage {
        Stage::Fresh => Some(DSERR_UNINITIALIZED),
        Stage::Ready => None,
    }
}

/// 段 `stage` の装置の Initialize(NULL) の次の段と答え。
///
/// # 契約
/// - 後: 作ったままなら済ませて DS_OK、済ませていればそのままで DSERR_ALREADYINITIALIZED @kani(dsound_stage)
const fn initialized(stage: Stage) -> (Stage, u32) {
    match stage {
        Stage::Fresh => (Stage::Ready, DS_OK),
        Stage::Ready => (Stage::Ready, DSERR_ALREADYINITIALIZED),
    }
}

/// ゲストの番地 `guid` の GUID が音を出す装置を指すか。NULL は既定の装置。
///
/// # Errors
///
/// 読めなければ拒む。
///
/// # 契約
/// - 後: NULL か [`endpoint::plays`] の GUID なら真 @test(prop_initialize_needs_a_playing_device) @test(sake::guests dsguid::the_default_host_matches_windows)
pub fn names_device(guest: &mut Guest<'_>, guid: Va) -> Result<bool, Halt> {
    if guid.get() == 0 {
        return Ok(true);
    }
    let bytes: [u8; 16] = refuse_fault(guest.read(guid), DsoundCase::UnreadableArgs)?;
    Ok(endpoint::plays(bytes))
}

/// `Initialize` — 作ったままの装置を使えるようにする。DirectSoundCreate の装置は済ませてある。
///
/// # Errors
///
/// 装置でないオブジェクトと、読めない GUID なら拒む。
///
/// # 契約
/// - 後: 音を出す装置を指さない GUID は作ったままの装置で DSERR_NODRIVER (最後のエラー 0)、作ったままなら済ませて DS_OK (最後のエラー 0)、済ませていれば DSERR_ALREADYINITIALIZED @test(prop_initialize_needs_a_playing_device) @test(sake::guests comdsound::the_default_host_matches_windows) @test(sake::guests dsguid::the_default_host_matches_windows)
pub fn initialize(mut view: Devices<'_>, (this, guid): (ComObject, Va)) -> Result<Answer, Halt> {
    let target = resolve(view.objects, this.0)?;
    let device = device(view.objects, target)?;
    if device.stage == Stage::Fresh && !names_device(&mut view.guest, guid)? {
        return Ok(Answer::fail(WinError::SUCCESS, DSERR_NODRIVER));
    }
    let (stage, answer) = initialized(device.stage);
    device.stage = stage;
    Ok(if answer == DS_OK { Answer::fail(WinError::SUCCESS, answer) } else { Answer::new(answer) })
}

/// `SetCooperativeLevel` — 実機: NULL の窓は E_INVALIDARG、レベル 1-4 は DS_OK で覚える、他は E_INVALIDARG。
/// 据え直せる (dsound.golden の coop-back-2)。
///
/// # Errors
///
/// 装置でないオブジェクトなら拒む。
///
/// # 契約
/// - 後: NULL の窓かレベル 1-4 の外なら E_INVALIDARG。1-4 は覚えて DS_OK @test(prop_the_cooperative_level_is_remembered) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
pub fn set_cooperative_level(view: Devices<'_>, (this, hwnd, level): (ComObject, Hwnd, Number)) -> Result<Answer, Halt> {
    let target = match ready_device(view.objects, this.0)? {
        Ok(target) => target,
        Err(answer) => return Ok(Answer::new(answer)),
    };
    if hwnd.0 == 0 || !(1..=4).contains(&level.0) {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let device = device(view.objects, target)?;
    device.coop_level = level.0;
    device.coop_hwnd = hwnd.0;
    Ok(Answer::new(DS_OK))
}

/// `GetCaps` — 実機: size 0x60・flags 0xf1f・最小 100・最大 200000 (dsound.golden)。
///
/// # Errors
///
/// DirectSound のオブジェクトでない、読めない大きさ、DSCAPS より小さい構造、書けない出力先なら拒む。
///
/// # 契約
/// - 後: 実機の装置の能力 (size 0x60・flags 0xf1f・100 から 200000) を書いて DS_OK @test(prop_the_device_reports_its_caps) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
pub fn get_caps(mut view: Devices<'_>, (this, caps): (ComObject, Va)) -> Result<Answer, Halt> {
    if let Err(answer) = ready_device(view.objects, this.0)? {
        return Ok(Answer::new(answer));
    }
    let [size] = refuse_fault(view.guest.words::<1>(caps), DsoundCase::UnreadableArgs)?;
    if size < 0x60 {
        return Err(refused(DsoundCase::CapsTooSmall));
    }
    let mut words = [0u32; 24];
    for (to, from) in words.iter_mut().zip([0x60, 0xf1f, 100, 200_000]) {
        *to = from;
    }
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    refuse_fault(view.guest.write(caps, &bytes), DsoundCase::UnwritableOut)?;
    Ok(Answer::new(DS_OK))
}

/// `VerifyCertification` — 実機は DS_UNCERTIFIED (1) を書いて DS_OK (guest/dsound8.golden の verify)。
///
/// # Errors
///
/// 装置でない、出力先 NULL (Windows で測っていない)、書けない出力先なら拒む。
///
/// # 契約
/// - 後: 1 を書いて DS_OK @test(prop_certification_and_speakers_are_reported) @test(sake::guests dsound8::the_default_host_matches_windows)
pub fn verify_certification(mut view: Devices<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    if let Err(answer) = ready_device(view.objects, this.0)? {
        return Ok(Answer::new(answer));
    }
    if out.get() == 0 {
        return Err(refused(DsoundCase::NullCertificationOut));
    }
    refuse_fault(view.guest.write_words(out, &[1]), DsoundCase::UnwritableOut)?;
    Ok(Answer::new(DS_OK))
}

/// `Compact` — 実機は何もせず DS_OK (dsound.golden の compact)。
///
/// # Errors
///
/// 装置でなければ拒む。
///
/// # 契約
/// - 後: DS_OK @test(prop_a_fresh_device_refuses_until_initialized) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
pub fn compact(view: Devices<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(match ready_device(view.objects, this.0)? {
        Ok(_) => DS_OK,
        Err(answer) => answer,
    }))
}

/// `GetSpeakerConfig` — 実機のこの環境の値。SetSpeakerConfig で変わらない。
///
/// # Errors
///
/// 装置でない、書けない出力先なら拒む。
///
/// # 契約
/// - 後: 出力先が NULL なら E_INVALIDARG、他は 0x00140004 を書いて DS_OK @test(prop_certification_and_speakers_are_reported) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
pub fn get_speaker_config(mut view: Devices<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    if let Err(answer) = ready_device(view.objects, this.0)? {
        return Ok(Answer::new(answer));
    }
    if out.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    refuse_fault(view.guest.write_words(out, &[SPEAKER_CONFIG]), DsoundCase::UnwritableOut)?;
    Ok(Answer::fail(WinError::SXS_KEY_NOT_FOUND, DS_OK))
}

/// `SetSpeakerConfig` が受ける値か。下の 8 ビットが構成の番号 (DSSPEAKER_DIRECTOUT の 0 から 5POINT1_SURROUND の 9)、次の 8 ビットは 0、上の 16 ビットは
/// ステレオ (4) だけが持てるスピーカーの開き (5 度から 180 度、0 は指定なし)。Windows 実機 guest/dsoundwidth.golden。
const fn speaker_config_taken(value: u32) -> bool {
    let [config, gap, ..] = value.to_le_bytes();
    let geometry = value >> 16;
    gap == 0 && config <= 9 && (geometry == 0 || (config == 4 && geometry >= 5 && geometry <= 180))
}

/// `SetSpeakerConfig` — 実機: 受ける値でも DS_OK を返すだけで値は変わらず、他は E_INVALIDARG。
///
/// # Errors
///
/// 装置でなければ拒む。
///
/// # 契約
/// - 後: [`speaker_config_taken`] の値なら DS_OK (値は変えない)、他は E_INVALIDARG @test(prop_certification_and_speakers_are_reported) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
pub fn set_speaker_config(view: Devices<'_>, (this, value): (ComObject, Number)) -> Result<Answer, Halt> {
    if let Err(answer) = ready_device(view.objects, this.0)? {
        return Ok(Answer::new(answer));
    }
    Ok(Answer::new(if speaker_config_taken(value.0) { DS_OK } else { E_INVALIDARG }))
}
