//! 再生・停止・位置の移動・周波数の変更。

use sake_save::Save;
use sake_winapi::args::{ComObject, Flags, Number, Offset, Reserved};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::playback::Playback;
use super::{Buffers, buffer, buffer_mut, resolve};
use crate::access::{Control, controllable};
use crate::cases::DsoundCase;
use crate::result::{DS_OK, DSERR_CONTROLUNAVAIL, DSERR_INVALIDCALL, E_INVALIDARG};
use crate::state::Play as Playing;
use crate::{frame, play};

/// DSBCAPS_LOCDEFER。
const LOCDEFER: u32 = 0x4_0000;

/// 出力と通知を進めた後の一手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Started {
    /// これから鳴らす。
    Synced {
        /// バッファ。
        target: u32,
        /// 繰り返すか。
        looping: bool,
    },
    /// 出力を始めた。
    Done {
        /// Play の答え。
        answer: u32,
    },
}

/// `Play` — 状態のビット 1 (ループなら 4 も)。位置は時計に錨を下ろして進む。
///
/// # 契約
/// - 拒む: バッファでないオブジェクトと、LOCDEFER のバッファの測っていない旗の組 @test(prop_playing_asks_for_the_output)
/// - 後: HRTF を LOCDEFER で頼んだバッファは、最初の再生と Stop の後の再生が DS_NO_VIRTUALIZATION、他の再生は DS_OK @test(sake::guests dsoundalg::the_default_host_matches_windows)。一次バッファのループしない再生は E_INVALIDARG @test(sake::guests dsprimary::the_default_host_matches_windows)。他は再生の錨を現在時刻に据えて DS_OK。ループのビットを覚える @test(prop_playing_asks_for_the_output) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
pub struct Play;

impl Operation for Play {
    type Args = (ComObject, Reserved, Number, Flags);
    type State<'a> = Buffers<'a>;
    type Ask = Playback;
    type Next = Started;

    fn start(view: Buffers<'_>, (this, reserved, priority, flags): Self::Args) -> Result<Step<Playback, Started>, Halt> {
        let played = buffer(view.objects, this.0)?;
        let kind = if played.primary.is_some() {
            play::Buffer::Primary
        } else if played.flags & LOCDEFER != 0 {
            play::Buffer::Deferred
        } else {
            play::Buffer::Plain
        };
        let looping = match play::looping(kind, play::Asked { reserved: reserved.0, priority: priority.0, flags: flags.0 }) {
            Ok(looping) => looping,
            Err(play::Refusal::InvalidArgument) => return Ok(Step::Done(Answer::new(E_INVALIDARG))),
            Err(play::Refusal::InvalidCall) => return Ok(Step::Done(Answer::new(DSERR_INVALIDCALL))),
            Err(play::Refusal::Unmeasured) => return Err(Halt::Refused(DsoundCase::DeferredPlayFlags.into())),
        };
        let target = resolve(view.objects, this.0)?;
        Ok(Step::Ask(Playback::Sync(target), Started::Synced { target, looping }))
    }

    fn resume(view: Buffers<'_>, next: Started, (): ()) -> Result<Step<Playback, Started>, Halt> {
        let (target, looping) = match next {
            Started::Synced { target, looping } => (target, looping),
            Started::Done { answer } => return Ok(Step::Done(Answer::new(answer))),
        };
        let now = view.now;
        let buffer = buffer_mut(view.objects, target)?;
        // 置き場所を決めるのは最初の再生と Stop の後の再生。鳴っている間と、鳴り終わって Stop していない間は知らせない
        // (guest/dsoundalg.golden)。
        let answer = if buffer.playing.is_none() { buffer.fallback.played() } else { DS_OK };
        if buffer.is_playing(now) {
            if looping == buffer.is_looping() {
                return Ok(Step::Done(Answer::new(DS_OK)));
            }
            buffer.pos = buffer.seen_position(now);
        } else if buffer.playing.is_some() {
            buffer.pos = 0;
        }
        buffer.notify_cursor = buffer.pos;
        buffer.notify_total = u64::from(buffer.pos);
        buffer.playing = Some(Playing { anchor: now, base: buffer.pos, looping });
        buffer.seek_output();
        Ok(Step::Ask(Playback::Started(target), Started::Done { answer }))
    }
}

/// 出力と通知を進めた後の一手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stopping {
    /// これから止める。
    Synced(u32),
    /// 出力を止めた。
    Done,
}

/// `Stop` — 実機: 止まっていても DS_OK (stop-stopped)。位置は戻らない (pos-after-stop-zero=0)。
///
/// # 契約
/// - 拒む: バッファでないオブジェクト @test(prop_only_buffers_answer)
/// - 後: 再生を止めて位置を保ち DS_OK。止まっていても DS_OK @test(prop_stopping_keeps_the_position) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
pub struct Stop;

impl Operation for Stop {
    type Args = (ComObject,);
    type State<'a> = Buffers<'a>;
    type Ask = Playback;
    type Next = Stopping;

    fn start(view: Buffers<'_>, (this,): Self::Args) -> Result<Step<Playback, Stopping>, Halt> {
        buffer(view.objects, this.0)?;
        let target = resolve(view.objects, this.0)?;
        Ok(Step::Ask(Playback::Sync(target), Stopping::Synced(target)))
    }

    fn resume(view: Buffers<'_>, next: Stopping, (): ()) -> Result<Step<Playback, Stopping>, Halt> {
        let Stopping::Synced(target) = next else { return Ok(Step::Done(Answer::new(DS_OK))) };
        let now = view.now;
        let buffer = buffer_mut(view.objects, target)?;
        let was_playing = buffer.is_playing(now);
        if buffer.playing.is_some() {
            buffer.pos = buffer.seen_position(now);
            buffer.playing = None;
        }
        Ok(Step::Ask(Playback::Stopped { target, was_playing }, Stopping::Done))
    }
}

/// 出力と通知を進めた後の一手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Seeking {
    /// これから移す。
    Synced {
        /// バッファ。
        target: u32,
        /// フレームの頭に揃えた移す先。
        to: u32,
    },
    /// 移した。
    Done,
}

/// `SetCurrentPosition` — 実機: 範囲の外は E_INVALIDARG (setpos-outside)。
///
/// # 契約
/// - 拒む: バッファでないオブジェクト @test(prop_only_buffers_answer)
/// - 後: 範囲の内なら位置を含むフレームの頭に据えて DS_OK、長さ以上は E_INVALIDARG、一次バッファは DSERR_INVALIDCALL @test(prop_seeking_moves_to_the_frame) @test(sake::dsound dsound::the_dsound_scenario_matches_windows) @test(sake::guests dsodd::the_default_host_matches_windows)
pub struct SetCurrentPosition;

impl Operation for SetCurrentPosition {
    type Args = (ComObject, Offset);
    type State<'a> = Buffers<'a>;
    type Ask = Playback;
    type Next = Seeking;

    fn start(view: Buffers<'_>, (this, position): Self::Args) -> Result<Step<Playback, Seeking>, Halt> {
        let asked = buffer(view.objects, this.0)?;
        if asked.primary.is_some() {
            return Ok(Step::Done(Answer::new(DSERR_INVALIDCALL)));
        }
        if position.0 >= asked.bytes.get() {
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        let to = frame::start(position.0, asked.wave.align);
        let target = resolve(view.objects, this.0)?;
        Ok(Step::Ask(Playback::Sync(target), Seeking::Synced { target, to }))
    }

    fn resume(view: Buffers<'_>, next: Seeking, (): ()) -> Result<Step<Playback, Seeking>, Halt> {
        let Seeking::Synced { target, to } = next else { return Ok(Step::Done(Answer::new(DS_OK))) };
        let now = view.now;
        let buffer = buffer_mut(view.objects, target)?;
        let from = buffer.position(now);
        if !buffer.is_playing(now) {
            buffer.playing = None;
        } else if let Some(play) = buffer.playing.as_mut() {
            play.base = to;
            play.anchor = now;
        }
        buffer.pos = to;
        buffer.seek_output();
        Ok(Step::Ask(Playback::Moved { target, from, to }, Seeking::Done))
    }
}

/// 出力と通知を進めた後の一手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Tuning {
    /// これから変える。
    Synced {
        /// バッファ。
        target: u32,
        /// 覚える周波数 (0 は元の rate)。
        frequency: u32,
    },
    /// 変えた。
    Done,
}

/// `SetFrequency` — 実機: 100 から 200000、0 は元に戻す。下も上も外は E_INVALIDARG (dsound.golden)。
///
/// # 契約
/// - 拒む: バッファでないオブジェクト @test(prop_only_buffers_answer)
/// - 後: 周波数が 100 から 200000 か 0 なら覚えて DS_OK、外は E_INVALIDARG、制御の旗の無いバッファは変えずに DSERR_CONTROLUNAVAIL @test(prop_a_new_frequency_keeps_the_position) @test(sake::dsound dsound::the_dsound_scenario_matches_windows) @test(sake::guests dsdup8::the_default_host_matches_windows)
pub struct SetFrequency;

impl Operation for SetFrequency {
    type Args = (ComObject, Number);
    type State<'a> = Buffers<'a>;
    type Ask = Playback;
    type Next = Tuning;

    fn start(view: Buffers<'_>, (this, frequency): Self::Args) -> Result<Step<Playback, Tuning>, Halt> {
        if frequency.0 != 0 && !(100..=200_000).contains(&frequency.0) {
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        if !controllable(buffer(view.objects, this.0)?.flags, Control::Frequency) {
            return Ok(Step::Done(Answer::new(DSERR_CONTROLUNAVAIL)));
        }
        let target = resolve(view.objects, this.0)?;
        Ok(Step::Ask(Playback::Sync(target), Tuning::Synced { target, frequency: frequency.0 }))
    }

    fn resume(view: Buffers<'_>, next: Tuning, (): ()) -> Result<Step<Playback, Tuning>, Halt> {
        let Tuning::Synced { target, frequency } = next else { return Ok(Step::Done(Answer::new(DS_OK))) };
        let now = view.now;
        let buffer = buffer_mut(view.objects, target)?;
        let rate = if frequency == 0 { buffer.wave.rate } else { frequency };
        if rate == buffer.frequency() {
            buffer.freq = frequency;
            return Ok(Step::Ask(Playback::Poke(target), Tuning::Done));
        }
        let current = buffer.position(now);
        if let Some(play) = buffer.playing.as_mut() {
            play.base = current;
            play.anchor = now;
        }
        buffer.pos = current;
        buffer.freq = frequency;
        Ok(Step::Ask(Playback::Reopen(target), Tuning::Done))
    }
}
