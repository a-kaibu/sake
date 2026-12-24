//! IDirectSound の、オブジェクトを作らない方法 (協調レベル・能力・Compact・スピーカーの構成・証明)。どれも Initialize を
//! 済ませた装置だけが受ける ([`super::stage::ready_device`])。

use crate::guest::Va;
use crate::win::args::{ComObject, Number};
use crate::win::user32::Hwnd;
use super::api::{DS_OK, E_INVALIDARG, SPEAKER_CONFIG, dobject_mut, dread, dwrite, u32_at};
use super::stage::ready_device;
use super::{Dsound, Kind};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::DsoundCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

/// SetCooperativeLevel — 実機: NULL の窓は E_INVALIDARG、レベル 1-4 は DS_OK で覚える、
/// 他は E_INVALIDARG。据え直せる (dsound.golden の coop-back-2)。
///
/// # 契約
/// - 拒む: 装置でないオブジェクトなら `End`
/// - 後: NULL の窓かレベル 1-4 の外なら E_INVALIDARG。1-4 は覚えて DS_OK @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Hwnd, Number)) -> Result<Reply, End>)]
pub(super) fn set_cooperative_level(ctx: &mut Ctx<'_, '_, Dsound>, (this, hwnd, level): (ComObject, Hwnd, Number)) -> Result<Reply, End> {
    const API: &str = "IDirectSound::SetCooperativeLevel";
    let target = match ready_device(ctx, API, this.0)? {
        Ok(target) => target,
        Err(answer) => return Ok(Reply::Return(answer)),
    };
    if hwnd.0 == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if !(1..=4).contains(&level.0) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let Kind::Device(device) = dobject_mut(ctx, API, target)? else { return Err(unsupported(API, DsoundCase::NotDevice)) };
    device.coop_level = level.0;
    device.coop_hwnd = hwnd.0;
    Ok(Reply::Return(DS_OK))
}

/// GetCaps — 実機: size 0x60・flags 0xf1f・最小 100・最大 200000 (dsound.golden)。
///
/// # 契約
/// - 拒む: DirectSound のオブジェクトでない、読めない大きさ、DSCAPS より小さい構造、書けない出力先なら `End`
/// - 後: 実機の装置の能力 (size 0x60・flags 0xf1f・100 から 200000) を書いて DS_OK @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_caps(ctx: &mut Ctx<'_, '_, Dsound>, (this, caps): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectSound::GetCaps";
    if let Err(answer) = ready_device(ctx, API, this.0)? {
        return Ok(Reply::Return(answer));
    }
    let size_bytes = dread(ctx, API, caps.get(), 4)?;
    let size = u32_at(&size_bytes, 0);
    if usize::try_from(size).map_or(true, |s| s < 0x60) {
        return Err(unsupported(API, DsoundCase::CapsTooSmall));
    }
    let mut bytes = Vec::with_capacity(0x60);
    for value in [0x60u32, 0xf1f, 100, 200_000] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.resize(0x60, 0);
    dwrite(ctx, API, caps.get(), &bytes)?;
    Ok(Reply::Return(DS_OK))
}

/// VerifyCertification — 実機は DS_UNCERTIFIED (1) を書いて DS_OK (guest/dsound8.golden の verify)。
///
/// # 契約
/// - 拒む: 装置でない、出力先 NULL (Windows で測っていない)、書けない出力先なら `End`
/// - 後: 1 を書いて DS_OK @test(sake::guests dsound8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn verify_certification(ctx: &mut Ctx<'_, '_, Dsound>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectSound8::VerifyCertification";
    const DS_UNCERTIFIED: u32 = 1;
    if let Err(answer) = ready_device(ctx, API, this.0)? {
        return Ok(Reply::Return(answer));
    }
    if out.get() == 0 {
        return Err(unsupported(API, DsoundCase::NullCertificationOut));
    }
    dwrite(ctx, API, out.get(), &DS_UNCERTIFIED.to_le_bytes())?;
    Ok(Reply::Return(DS_OK))
}

/// Compact — 実機は何もせず DS_OK (dsound.golden の compact)。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: DS_OK @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn compact(ctx: &mut Ctx<'_, '_, Dsound>, (this,): (ComObject,)) -> Result<Reply, End> {
    if let Err(answer) = ready_device(ctx, "IDirectSound::Compact", this.0)? {
        return Ok(Reply::Return(answer));
    }
    Ok(Reply::Return(DS_OK))
}

/// GetSpeakerConfig — 実機のこの環境の値 0x00140004。SetSpeakerConfig で変わらない。
///
/// # 契約
/// - 拒む: 装置でない、出力が NULL、書けない出力先なら `End` または E_INVALIDARG
/// - 後: 0x00140004 を書いて DS_OK @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_speaker_config(ctx: &mut Ctx<'_, '_, Dsound>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectSound::GetSpeakerConfig";
    if let Err(answer) = ready_device(ctx, API, this.0)? {
        return Ok(Reply::Return(answer));
    }
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    dwrite(ctx, API, out.get(), &SPEAKER_CONFIG.to_le_bytes())?;
    ctx.set_last_error(WinError::SXS_KEY_NOT_FOUND)?;
    Ok(Reply::Return(DS_OK))
}

/// SetSpeakerConfig — 実機: 0 は DS_OK だが値は変わらず、0xffffffff は E_INVALIDARG。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 0 なら DS_OK (値は変えない)、0xffffffff なら E_INVALIDARG @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Number)) -> Result<Reply, End>)]
pub(super) fn set_speaker_config(ctx: &mut Ctx<'_, '_, Dsound>, (this, value): (ComObject, Number)) -> Result<Reply, End> {
    if let Err(answer) = ready_device(ctx, "IDirectSound::SetSpeakerConfig", this.0)? {
        return Ok(Reply::Return(answer));
    }
    Ok(Reply::Return(if value.0 == 0 { DS_OK } else { E_INVALIDARG }))
}
