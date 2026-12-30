//! 周波数を変える。

use sake::win::args::{ComObject, Number};
use sake_dsound_core::access::{Control, controllable};
use super::super::api::{DSERR_CONTROLUNAVAIL, DS_OK, E_INVALIDARG};
use super::super::playback;
use sake::end::End;
use sake::win::ctx::Ctx;
use super::super::Dsound;
use sake::win::Reply;
use super::*;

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
