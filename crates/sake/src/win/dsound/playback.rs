//! 二次バッファごとに、仮想時計で消費した完全なフレームをホストへ渡す。
//! COM の番地は 16 の倍数なので、奇数の waveOut の流れとは重ならない。

use super::{Buffer, Kind, api, gain};
use sake_cpu::integer::saturating_usize_from_u64;
use crate::end::End;
use crate::host::{Output, Sound, SoundFormat, SoundStream};
use crate::win::{Env, Windows, state};

const API: &str = "IDirectSoundBuffer::Play";

/// # 契約
/// - 前: なし
/// - 後: 指定位置を含むフレームの先頭
fn aligned(position: u64, block: u16) -> u64 {
    position.saturating_sub(position.checked_rem(u64::from(block)).unwrap_or(0))
}

/// # 契約
/// - 前: target はバッファの本体の番地
/// - 拒む: ホストへ渡せない PCM 形式なら End
/// - 後: 再生中の二次バッファの流れを一度だけ開き、再生の起点から出力を始める
/// - 変える: buffer, env
/// - 失敗: 何も変えない
pub(super) fn open(buffer: &mut Buffer, env: &mut Env<'_>, target: u32) -> Result<(), End> {
    if buffer.primary || buffer.output.is_some() || !buffer.is_playing(env.kernel.now()) {
        return Ok(());
    }
    let rate = buffer.frequency();
    let avg = rate.saturating_mul(u32::from(buffer.align));
    if rate > 200_000 || crate::win::winmm::device::Pcm::new(1, buffer.channels, rate, avg, buffer.align, buffer.bits).is_err()
        || buffer.bytes.checked_rem(u32::from(buffer.align)) != Some(0)
    {
        return Err(crate::win::api::unsupported(API, "出力できない PCM 形式またはフレームに揃わない長さ"));
    }
    let format = SoundFormat { rate, channels: buffer.channels, bits: buffer.bits };
    env.outputs.push(Output::Sound(Sound::Open { stream: SoundStream(target), format }));
    buffer.output = Some(aligned(u64::from(buffer.pos), buffer.align));
    Ok(())
}

/// # 契約
/// - 前: target はバッファの本体の番地
/// - 後: 開いた出力だけを一度閉じる
/// - 変える: buffer, env
pub(crate) fn close(buffer: &mut Buffer, env: &mut Env<'_>, target: u32) {
    if buffer.output.take().is_some() {
        env.outputs.push(Output::Sound(Sound::Close { stream: SoundStream(target) }));
    }
}

/// # 契約
/// - 前: target はバッファの本体の番地
/// - 拒む: バッファが無いか音のデータを読めなければ End
/// - 後: 既に渡した区間を除き、折り返した回数も含めて順に出力する。自然終了なら流れを閉じる
/// - 変える: env, win.dsound
/// - 失敗: 変えうる env — 音の読み出しや出力の途中で止まる
pub(super) fn advance(win: &mut Windows, env: &mut Env<'_>, target: u32) -> Result<(), End> {
    let Kind::Buffer(buffer) = api::dobject(win, API, target)? else { return Err(state("音のバッファが無い")) };
    let Some(mut sent) = buffer.output else { return Ok(()) };
    let play = buffer.playing.ok_or(state("音の再生の起点が無い"))?;
    let (base, len) = buffer.memory.ok_or(state("音のメモリが無い"))?;
    let now = env.kernel.now();
    let total = u64::from(play.base).saturating_add(buffer.advanced(play, now));
    let size = u64::from(len);
    let ended = !play.looping && total >= size;
    let until = aligned(if ended { size } else { total }, buffer.align);
    while sent < until {
        let offset = sent.checked_rem(size).ok_or(state("空の音のバッファ"))?;
        let count = until.saturating_sub(sent).min(size.saturating_sub(offset));
        let addr = base.checked_add(u32::try_from(offset).map_err(|_| state("音の位置"))?).ok_or(state("音の番地"))?;
        // 再生はゲストの実行の外で進む — 読めないバッファは無音として扱う (例外を返す場所が無い)。
        let mut bytes = vec![0u8; saturating_usize_from_u64(count)];
        let _ = env.mem(win.process, |mem| mem.read(crate::guest::Va::new(addr), &mut bytes))?;
        gain::apply(&mut bytes, buffer.bits, buffer.channels, buffer.volume, buffer.pan);
        env.outputs.push(Output::Sound(Sound::Play { stream: SoundStream(target), at: now, bytes }));
        sent = sent.saturating_add(count);
    }
    let Kind::Buffer(buffer) = api::dobject_mut(win, API, target)? else { return Err(state("音のバッファが無い")) };
    if ended {
        close(buffer, env, target);
    } else {
        buffer.output = Some(sent);
    }
    Ok(())
}

/// # 契約
/// - 前: 再生の起点を pos に移した直後
/// - 後: 移動で飛ばした区間を鳴らさず、次の出力を移動先から始める
/// - 変える: buffer
pub(super) fn seek(buffer: &mut Buffer) {
    if buffer.output.is_some() {
        buffer.output = Some(aligned(u64::from(buffer.pos), buffer.align));
    }
}
