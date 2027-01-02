//! ソース声の音の流れ: 拍で混ぜた標本 ([`Piece`]) をホストへ渡す。
//!
//! 流れは主の声のチャンネルの数の単精度で、周波数は声のもの。比の変更は流れの速さとして渡し、周波数の変換と、流れどうしの
//! 足し合わせはホストが行う。

use kome::ProcessId;
use sake::end::End;
use sake::host::{Output, Sound, SoundFormat, SoundSample, SoundSpeed, SoundStream};
use sake::win::api::Dll;
use sake::win::ctx::Ctx;
use sake::win::leaf::Loans;
use sake::win::{Env, state};
use sake_xaudio2_core::mix::Piece;

use super::state::Xaudio2;
use sake_xaudio2_core::state::Heard;

/// 拍で混ぜた音をホストへ渡す。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32, Vec<Piece>) -> Result<(), End>)]
pub(super) fn play(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32, pieces: Vec<Piece>) -> Result<(), End> {
    let now = ctx.now();
    let (audio, _, env) = ctx.parts();
    let found = audio.instance_mut(engine)?;
    for piece in pieces {
        let stream = SoundStream(piece.voice.0);
        let format = SoundFormat { rate: piece.rate.hertz(), channels: piece.channels.count(), sample: SoundSample::Float32 };
        let heard = found.heard.entry(piece.voice.0).or_insert(Heard { open: None, speed: SoundSpeed::NORMAL });
        if heard.open != Some(format) {
            close(heard, env, stream);
            env.outputs.push(Output::Sound(Sound::Open { stream, format }));
            heard.open = Some(format);
        }
        let speed = SoundSpeed::new(piece.ratio.value()).ok_or(state("XAudio2 の比が正の数でない"))?;
        if speed != heard.speed {
            env.outputs.push(Output::Sound(Sound::Speed { stream, speed }));
            heard.speed = speed;
        }
        let bytes = piece.samples.iter().flat_map(|sample| sample.to_le_bytes()).collect();
        env.outputs.push(Output::Sound(Sound::Play { stream, at: now, bytes }));
    }
    Ok(())
}

/// 流れを閉じる。開いていなければ何もしない。
#[flux_rs::spec(fn(&mut Heard, &mut Env, SoundStream))]
pub(super) fn close(heard: &mut Heard, env: &mut Env<'_>, stream: SoundStream) {
    if heard.open.take().is_some() {
        env.outputs.push(Output::Sound(Sound::Close { stream }));
    }
    heard.speed = SoundSpeed::NORMAL;
}

/// 開いている全ての流れを閉じる (実行かプロセスの終わり)。
pub(super) fn release_host(loans: &mut Loans<'_>, process: ProcessId, env: &mut Env<'_>) {
    let Some(audio) = loans.kept::<Xaudio2>(process, Dll::Xaudio2_9) else { return };
    for instance in audio.engines.values_mut() {
        for (voice, heard) in &mut instance.heard {
            close(heard, env, SoundStream(*voice));
        }
    }
}
