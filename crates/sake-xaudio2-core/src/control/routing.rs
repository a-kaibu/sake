//! 声の送り先の列の読み込みと、IXAudio2Voice::SetOutputVoices。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::{Controlling, Outcome, REFUSED, Request, S_OK, caller, found, instance_mut};
use crate::args::VoiceRef;
use crate::engine::{Caller, Engine, Sender, SendsError, Target};
use crate::format::Speakers;
use crate::queries::VoiceCase;
use crate::voice::{Kind, NO_SRC, Send, SendFiltering, VoiceId};

/// XAUDIO2_SEND_USEFILTER。
const SEND_USE_FILTER: u32 = 0x80;

/// 送り先の列 `list` を読んで確かめる。NULL なら主の声だけ。受けない列は `None`。
///
/// # 契約
/// - 後: 返す列は `engine` の受けるもの @test(prop_output_voices_answer)
///
/// # Errors
///
/// 列が読めなければ [`Halt::Fault`]、声でない送り先は [`Halt::Refused`]。
pub fn sends_at(guest: &mut Guest<'_>, engine: &Engine, list: Va, sender: Sender) -> Result<Option<Vec<Send>>, Halt> {
    let mut targets = Vec::new();
    if list.get() != 0 {
        let [count, first] = guest.words(list)?;
        // 同じ声へは二度送れないので、声の数より多い列は受けない。
        if !usize::try_from(count).is_ok_and(|count| count <= engine.count()) {
            return Ok(None);
        }
        for index in 0..count {
            let [flags, to] = guest.words(Va::new(first).wrapping_add(index.wrapping_mul(8)))?;
            if flags & !SEND_USE_FILTER != 0 {
                return Ok(None);
            }
            let filtering = if flags == 0 { SendFiltering::Without } else { SendFiltering::With };
            targets.push(Target { to: VoiceId(to), filtering });
        }
    }
    let asked = (list.get() != 0).then_some(targets.as_slice());
    match engine.sends(sender, asked) {
        Ok(sends) => Ok(Some(sends)),
        Err(SendsError::Refused) => Ok(None),
        Err(SendsError::NotVoice) => Err(Halt::Refused(VoiceCase::NotVoice.into())),
    }
}

/// IXAudio2Voice::SetOutputVoices — 行列とフィルタは、同じ送り先でも初めに戻る。
pub struct SetOutputVoices;

impl Request for SetOutputVoices {
    type Args = (VoiceRef, Va);

    fn run(state: &mut Controlling<'_>, (VoiceRef(this), list): Self::Args) -> Result<Outcome, Halt> {
        let (engine, voice) = found(state.engines, state.voices, this)?;
        let (stage, speakers) = match voice.kind() {
            Kind::Source(source) => (None, source.format().speakers()),
            Kind::Submix { stage } => (Some(*stage), Speakers::Usual),
            Kind::Master => return Ok(Outcome::Answer(REFUSED)),
        };
        let fixed = (voice.source().is_some() && voice.flags() & NO_SRC != 0).then_some(voice.rate());
        let sender = Sender { stage, channels: voice.channels(), speakers, fixed };
        if caller(state, engine)? == Caller::Sound {
            return Ok(Outcome::Answer(REFUSED));
        }
        let held = state.engines.get(&engine).ok_or(Halt::Broken(sake_core::end::Broken::State("XAudio2 のエンジンが無い")))?;
        let Some(sends) = sends_at(&mut state.guest, &held.engine, list, sender)? else { return Ok(Outcome::Answer(REFUSED)) };
        let now = state.now;
        instance_mut(state, engine)?.engine.set_sends(VoiceId(this), sends, now);
        Ok(Outcome::Answer(S_OK))
    }
}
