//! 音量・左右・周波数を尋ねて変える。

use sake::guest::Va;
use sake::win::args::{ComObject, Number};
use super::super::version::{Control, controllable};
use super::super::api::{DSERR_CONTROLUNAVAIL, DS_OK, E_INVALIDARG, dwrite};
use super::super::playback;
use sake_dsound_core::gain;
use sake::end::End;
use sake::win::ctx::Ctx;
use super::super::Dsound;
use sake::win::Reply;
use super::*;

/// 制御 `control` の今の値を `out` に書く。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトか、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_INVALIDARG、制御の旗が無ければ触れずに DSERR_CONTROLUNAVAIL、他は値を書いて DS_OK @test(sake::guests dsdup8::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32, u32), Control) -> Result<Reply, End>)]
pub(super) fn read_control(ctx: &mut Ctx<'_, '_, Dsound>, (this, out): (u32, u32), control: Control) -> Result<Reply, End> {
    let buffer = buffer(ctx, API, this)?;
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if !controllable(buffer.flags, control) {
        return Ok(Reply::Return(DSERR_CONTROLUNAVAIL));
    }
    let value = match control {
        Control::Volume => buffer.volume.to_le_bytes(),
        Control::Pan => buffer.pan.to_le_bytes(),
        Control::Frequency => buffer.frequency().to_le_bytes(),
    };
    dwrite(ctx, API, out, &value)?;
    Ok(Reply::Return(DS_OK))
}

/// GetVolume — 音量 (100 分の 1 デシベル)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトか、書けない出力先なら `End`
/// - 後: 音量を書いて DS_OK、出力先が NULL なら E_INVALIDARG @test(sake::dsound dsound::the_dsound_scenario_matches_windows)。制御の旗の無いバッファは出力に触れずに DSERR_CONTROLUNAVAIL @test(sake::guests dsdup8::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn get_volume(ctx: &mut Ctx<'_, '_, Dsound>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    read_control(ctx, (this.0, out.get()), Control::Volume)
}

/// SetVolume — 実機: 0 から -10000。正も -10000 より下も E_INVALIDARG (dsound.golden)。一次バッファは
/// [`gain::primary_volume`] の段へ丸めて覚える (dsoundrandom.golden)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトなら `End`
/// - 後: 音量が 0 から -10000 なら覚えて DS_OK、外は E_INVALIDARG @test(sake::dsound dsound::the_dsound_scenario_matches_windows)。制御の旗の無いバッファは変えずに DSERR_CONTROLUNAVAIL @test(sake::guests dsdup8::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Number)) -> Result<Reply, End>)]
pub(crate) fn set_volume(ctx: &mut Ctx<'_, '_, Dsound>, (this, volume): (ComObject, Number)) -> Result<Reply, End> {
    set_level(ctx, this.0, Level::Volume, volume.0)
}

/// バッファの符号つきの水準 — 音量 (0 から -10000) とパン (±10000)。
#[derive(Clone, Copy)]
pub(super) enum Level {
    Volume,
    Pan,
}

/// 水準を変える。実機は範囲の外を E_INVALIDARG で断る (dsound.golden)。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32, Level, u32) -> Result<Reply, End>)]
pub(super) fn set_level(ctx: &mut Ctx<'_, '_, Dsound>, this: u32, level: Level, value: u32) -> Result<Reply, End> {
    let value = i32::from_le_bytes(value.to_le_bytes());
    let (range, control) = match level {
        Level::Volume => (-10000..=0, Control::Volume),
        Level::Pan => (-10000..=10000, Control::Pan),
    };
    if !range.contains(&value) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if !controllable(buffer(ctx, API, this)?.flags, control) {
        return Ok(Reply::Return(DSERR_CONTROLUNAVAIL));
    }
    playback::advance(ctx, super::super::api::resolve_buffer(ctx, API, this)?)?;
    let buffer = buffer_mut(ctx, API, this)?;
    match level {
        Level::Volume if buffer.primary.is_some() => buffer.volume = gain::primary_volume(value),
        Level::Volume => buffer.volume = value,
        Level::Pan => buffer.pan = value,
    }
    Ok(Reply::Return(DS_OK))
}

/// GetPan — パン。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトか、書けない出力先なら `End`
/// - 後: パンを書いて DS_OK、出力先が NULL なら E_INVALIDARG @test(sake::dsound dsound::the_dsound_scenario_matches_windows)。制御の旗の無いバッファは出力に触れずに DSERR_CONTROLUNAVAIL @test(sake::guests dsdup8::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn get_pan(ctx: &mut Ctx<'_, '_, Dsound>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    read_control(ctx, (this.0, out.get()), Control::Pan)
}

/// SetPan — 実機: ±10000 の内。外は E_INVALIDARG (dsound.golden の setpan-over)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトなら `End`
/// - 後: パンが ±10000 なら覚えて DS_OK、外は E_INVALIDARG @test(sake::dsound dsound::the_dsound_scenario_matches_windows)。制御の旗の無いバッファは変えずに DSERR_CONTROLUNAVAIL @test(sake::guests dsdup8::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Number)) -> Result<Reply, End>)]
pub(crate) fn set_pan(ctx: &mut Ctx<'_, '_, Dsound>, (this, pan): (ComObject, Number)) -> Result<Reply, End> {
    set_level(ctx, this.0, Level::Pan, pan.0)
}

/// GetFrequency — 実機: 0 のときは元の rate を返す (dsound.golden の freq-after)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトか、書けない出力先なら `End`
/// - 後: 再生の周波数 (0 なら元の rate) を書いて DS_OK、出力先が NULL なら E_INVALIDARG @test(sake::dsound dsound::the_dsound_scenario_matches_windows)。制御の旗の無いバッファ (一次バッファは持てない) は出力に触れずに DSERR_CONTROLUNAVAIL @test(sake::guests dsdesc::the_default_host_matches_windows) @test(sake::guests dsdup8::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn get_frequency(ctx: &mut Ctx<'_, '_, Dsound>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    read_control(ctx, (this.0, out.get()), Control::Frequency)
}

/// SetFrequency — 実機: 100 から 200000、0 は元に戻す。下も上も外は E_INVALIDARG (dsound.golden)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトなら `End`
/// - 後: 周波数が 100 から 200000 か 0 なら覚えて DS_OK、外は E_INVALIDARG @test(sake::dsound dsound::the_dsound_scenario_matches_windows)。制御の旗の無いバッファは変えずに DSERR_CONTROLUNAVAIL @test(sake::guests dsdup8::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 周波数を変えた後で通知のスレッドの合図に失敗することがある
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Number)) -> Result<Reply, End>)]
pub(crate) fn set_frequency(ctx: &mut Ctx<'_, '_, Dsound>, (this, freq): (ComObject, Number)) -> Result<Reply, End> {
    if freq.0 != 0 && !(100..=200_000).contains(&freq.0) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if !controllable(buffer(ctx, API, this.0)?.flags, Control::Frequency) {
        return Ok(Reply::Return(DSERR_CONTROLUNAVAIL));
    }
    let target = super::super::api::resolve_buffer(ctx, API, this.0)?;
    let now = ctx.now();
    sync_playback(ctx, target)?;
    {
        let (buffer, env) = buffer_env(ctx, API, this.0)?;
        let rate = if freq.0 == 0 { buffer.wave.rate } else { freq.0 };
        if rate == buffer.frequency() {
            buffer.freq = freq.0;
        } else {
            let current = buffer.position(now);
            if let Some(play) = buffer.playing.as_mut() {
                play.base = current;
                play.anchor = now;
            }
            buffer.pos = current;
            playback::close(buffer, env, target);
            buffer.freq = freq.0;
            playback::open(buffer, env, target)?;
        }
    }
    super::super::notify::poke_service(ctx, target)?;
    Ok(Reply::Return(DS_OK))
}
