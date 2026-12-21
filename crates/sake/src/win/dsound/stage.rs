//! 装置の段: CoCreateInstance で作った装置は Initialize を済ませるまで、IUnknown の方法と Initialize の他を拒む
//! (Windows 実機 guest/comdsound.golden)。段を見ずに装置を引く道はこのモジュールの中だけにあり、他の方法は
//! [`ready_device`] でしか装置を引けない。

use super::api::{DS_OK, DSERR_ALREADYINITIALIZED, DSERR_UNINITIALIZED, dobject, dobject_mut};
use super::{Dsound, Kind};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::DsoundCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

/// 装置が Initialize を済ませたか (Windows 実機 guest/comdsound.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    /// CoCreateInstance で作ったまま: IUnknown の方法と Initialize だけが働き、他は DSERR_UNINITIALIZED。
    Fresh,
    /// DirectSoundCreate・DirectSoundCreate8 で作ったか、Initialize が成功した。
    Ready,
}

/// 装置のオブジェクトの番地 — IUnknown の facade なら本体に辿る (集約の内側)。
///
/// # 契約
/// - 拒む: DirectSound のオブジェクトでなければ `End`
/// - 後: DeviceUnknown なら本体の番地、他はそのままの番地
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Dsound>, &str, u32) -> Result<u32, End>)]
fn resolve_device(ctx: &Ctx<'_, '_, Dsound>, api: &'static str, this: u32) -> Result<u32, End> {
    match dobject(ctx, api, this)? {
        Kind::DeviceUnknown { device, .. } => Ok(*device),
        Kind::Device(_) | Kind::Buffer(_) | Kind::BufferUnknown { .. } | Kind::Notify { .. } | Kind::NotifyUnknown { .. } => Ok(this),
    }
}

/// Initialize を済ませた装置の番地。IDirectSound の方法は、IUnknown の三つと Initialize の他はこれで装置を引く
/// (段を見ずに装置を引く [`resolve_device`] はこのモジュールの外から呼べない)。
///
/// # 契約
/// - 拒む: DirectSound のオブジェクトでないか、装置でなければ `End`
/// - 後: 済ませた装置 (IUnknown の facade なら本体) の番地。済ませていなければ `Err(DSERR_UNINITIALIZED)` を方法の答えとして返す @test(sake::guests comdsound::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Dsound>, &str, u32) -> Result<Result<u32, u32>, End>)]
pub(super) fn ready_device(ctx: &Ctx<'_, '_, Dsound>, api: &'static str, this: u32) -> Result<Result<u32, u32>, End> {
    let target = resolve_device(ctx, api, this)?;
    let Kind::Device(device) = dobject(ctx, api, target)? else { return Err(unsupported(api, DsoundCase::NotDevice)) };
    Ok(before_initialize(device.stage).map_or(Ok(target), Err))
}

/// 段 `stage` の装置の、Initialize を要る方法の答え (要ることをしてよければ `None`)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 作ったままなら DSERR_UNINITIALIZED、済ませていれば `None` @kani(dsound_stage)
///
/// 篩型で絞らない: 段はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(Stage) -> Option<u32>)]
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
///
/// 篩型で絞らない: 段はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(Stage) -> (Stage, u32))]
const fn initialized(stage: Stage) -> (Stage, u32) {
    match stage {
        Stage::Fresh => (Stage::Ready, DS_OK),
        Stage::Ready => (Stage::Ready, DSERR_ALREADYINITIALIZED),
    }
}

/// Initialize — 作ったままの装置を使えるようにする。DirectSoundCreate の装置は済ませてある。
///
/// # 契約
/// - 拒む: 装置でない、作ったままの装置への規定でない装置の GUID なら `End`
/// - 後: 作ったままの装置は済ませて DS_OK と最後のエラー 0、済ませた装置は DSERR_ALREADYINITIALIZED @test(sake::dsound dsound::the_dsound_scenario_matches_windows) @test(sake::guests comdsound::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 済ませた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn initialize(ctx: &mut Ctx<'_, '_, Dsound>, (this, guid): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectSound::Initialize";
    let target = resolve_device(ctx, API, this)?;
    let Kind::Device(device) = dobject_mut(ctx, API, target)? else { return Err(unsupported(API, DsoundCase::NotDevice)) };
    if guid != 0 && device.stage == Stage::Fresh {
        return Err(unsupported(API, DsoundCase::OtherDeviceGuid));
    }
    let (stage, answer) = initialized(device.stage);
    device.stage = stage;
    if answer == DS_OK {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(answer))
}

#[cfg(kani)]
mod proofs {
    use super::{Stage, before_initialize, initialized};

    /// 装置の段: 作ったままなら Initialize を要る方法は DSERR_UNINITIALIZED で、Initialize が DS_OK で済ませる。済ませた装置は
    /// 方法を拒まず、Initialize は DSERR_ALREADYINITIALIZED で段を変えない。
    #[kani::proof]
    #[kani::unwind(1)]
    fn dsound_stage() {
        assert_eq!(before_initialize(Stage::Fresh), Some(0x8878_00AA));
        assert_eq!(before_initialize(Stage::Ready), None);
        assert_eq!(initialized(Stage::Fresh), (Stage::Ready, 0));
        assert_eq!(initialized(Stage::Ready), (Stage::Ready, 0x8878_0082));
    }
}
