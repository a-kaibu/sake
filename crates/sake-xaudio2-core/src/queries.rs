//! 声の状態を尋ねる IXAudio2Voice と IXAudio2SourceVoice の方法。ゲストの番地へ書くだけで、声もエンジンも変えない。

use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::args::{ChannelCount, EffectIndex, StateFlags, VoiceRef};
use crate::state::Instance;
use crate::voice::{Kind, Voice};

#[cfg(test)]
mod tests;

sake_core::cases! {
    /// 声を尋ねる方法の、扱わない使い方。
    VoiceCase {
        DefaultMatrix = "既定の行列を Windows で測っていない送り方 (9 チャンネル以上か、既定でない話者の配置)",
        NotVoice = "このエンジンの声でないポインタ",
    }
}

/// S_OK。
const S_OK: u32 = 0;
/// XAUDIO2_VOICE_NOSAMPLESPLAYED。
const NO_PLAYED: u32 = 0x100;
/// XAUDIO2_VOICE_NOPITCH と XAUDIO2_VOICE_NOSRC。
const NO_RATIO: u32 = crate::voice::NO_PITCH | crate::voice::NO_SRC;

/// 声を尋ねる方法の借りるもの。
pub struct Looking<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// エンジンの番地ごとの IXAudio2。
    pub engines: &'a BTreeMap<u32, Instance>,
    /// 声の番地から、そのエンジンの番地。
    pub voices: &'a BTreeMap<u32, u32>,
}

/// 声 `this` のエンジンと声。
fn found<'a>(engines: &'a BTreeMap<u32, Instance>, voices: &BTreeMap<u32, u32>, this: u32) -> Result<(&'a Instance, &'a Voice), Halt> {
    let (engine, voice) = crate::control::found(engines, voices, this)?;
    let instance = engines.get(&engine).ok_or(Halt::Broken(sake_core::end::Broken::State("XAudio2 のエンジンが無い")))?;
    Ok((instance, voice))
}

/// 主の声か。
const fn master(voice: &Voice) -> bool {
    matches!(voice.kind(), Kind::Master)
}

/// `words` を順に並べたバイト。
fn word_bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// 単精度の数を並べたバイト。
fn number_bytes(numbers: &[f32]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
}

/// `out` が 0 でなければ `bytes` を書き、S_OK を返す。
fn put(guest: &mut Guest<'_>, out: Va, bytes: &[u8]) -> Result<Answer, Halt> {
    if out.get() != 0 {
        guest.write(out, bytes)?;
    }
    Ok(Answer::new(S_OK))
}

/// IXAudio2Voice::GetVoiceDetails — 作った旗、今の旗 (同じ)、チャンネルの数、周波数。
///
/// # 契約
/// - 後: 4 語を書いて S_OK。出力先が 0 なら何も書かない @test(prop_queries_answer)
///
/// # Errors
///
/// 声でなければ [`Halt::Refused`]、書けなければ [`Halt::Fault`]。
pub fn get_voice_details(mut view: Looking<'_>, (VoiceRef(this), out): (VoiceRef, Va)) -> Result<Answer, Halt> {
    let (_, voice) = found(view.engines, view.voices, this)?;
    let words = [voice.flags(), voice.flags(), u32::from(voice.channels().count()), voice.rate().hertz()];
    put(&mut view.guest, out, &word_bytes(&words))
}

/// IXAudio2Voice::GetVoiceDetails (2.7) — 作った旗、チャンネルの数、周波数。今の旗の欄は無い。
///
/// # 契約
/// - 後: 3 語を書いて S_OK。出力先が 0 なら何も書かない @test(prop_queries_answer)
///
/// # Errors
///
/// 声でなければ [`Halt::Refused`]、書けなければ [`Halt::Fault`]。
pub fn get_legacy_voice_details(mut view: Looking<'_>, (VoiceRef(this), out): (VoiceRef, Va)) -> Result<Answer, Halt> {
    let (_, voice) = found(view.engines, view.voices, this)?;
    let words = [voice.flags(), u32::from(voice.channels().count()), voice.rate().hertz()];
    put(&mut view.guest, out, &word_bytes(&words))
}

/// IXAudio2Voice::GetFilterParameters。主の声では何も書かない。
///
/// # 契約
/// - 後: S_OK @test(prop_queries_answer)
///
/// # Errors
///
/// 声でなければ [`Halt::Refused`]、書けなければ [`Halt::Fault`]。
pub fn get_filter_parameters(mut view: Looking<'_>, (VoiceRef(this), out): (VoiceRef, Va)) -> Result<Answer, Halt> {
    let (_, voice) = found(view.engines, view.voices, this)?;
    if master(voice) {
        return Ok(Answer::new(S_OK));
    }
    put(&mut view.guest, out, &word_bytes(&voice.filter().words()))
}

/// IXAudio2Voice::GetOutputFilterParameters。送り先でなければ何も書かない。
///
/// # 契約
/// - 後: S_OK @test(prop_queries_answer)
///
/// # Errors
///
/// 声でなければ [`Halt::Refused`]、書けなければ [`Halt::Fault`]。
pub fn get_output_filter_parameters(mut view: Looking<'_>, (VoiceRef(this), VoiceRef(to), out): (VoiceRef, VoiceRef, Va)) -> Result<Answer, Halt> {
    let (_, voice) = found(view.engines, view.voices, this)?;
    match voice.send_to(to) {
        Some(send) => put(&mut view.guest, out, &word_bytes(&send.filter().words())),
        None => Ok(Answer::new(S_OK)),
    }
}

/// IXAudio2Voice::GetVolume — 頼んだ音量 (溜めた変更でもすぐ)。
///
/// # 契約
/// - 後: S_OK @test(prop_queries_answer)
///
/// # Errors
///
/// 声でなければ [`Halt::Refused`]、書けなければ [`Halt::Fault`]。
pub fn get_volume(mut view: Looking<'_>, (VoiceRef(this), out): (VoiceRef, Va)) -> Result<Answer, Halt> {
    let (_, voice) = found(view.engines, view.voices, this)?;
    put(&mut view.guest, out, &voice.volume().to_le_bytes())
}

/// IXAudio2Voice::GetChannelVolumes。数が声のチャンネルの数でないか、主の声なら何も書かない。
///
/// # 契約
/// - 後: S_OK @test(prop_queries_answer)
///
/// # Errors
///
/// 声でなければ [`Halt::Refused`]、書けなければ [`Halt::Fault`]。
pub fn get_channel_volumes(mut view: Looking<'_>, (VoiceRef(this), ChannelCount(channels), out): (VoiceRef, ChannelCount, Va)) -> Result<Answer, Halt> {
    let (_, voice) = found(view.engines, view.voices, this)?;
    if master(voice) || channels != u32::from(voice.channels().count()) {
        return Ok(Answer::new(S_OK));
    }
    put(&mut view.guest, out, &number_bytes(voice.levels()))
}

/// IXAudio2Voice::GetOutputMatrix。送り先でないか、行列の形が合わなければ何も書かない。
///
/// # 契約
/// - 後: S_OK @test(prop_queries_answer)
///
/// # Errors
///
/// 声でなければ [`Halt::Refused`]、書く行列が Windows で測っていない既定のものなら [`Halt::Refused`]、書けなければ
/// [`Halt::Fault`]。
pub fn get_output_matrix(mut view: Looking<'_>, (VoiceRef(this), VoiceRef(to), ChannelCount(from), ChannelCount(into), out): (VoiceRef, VoiceRef, ChannelCount, ChannelCount, Va)) -> Result<Answer, Halt> {
    let (instance, voice) = found(view.engines, view.voices, this)?;
    let Some(send) = voice.send_to(to).filter(|_| out.get() != 0) else { return Ok(Answer::new(S_OK)) };
    let target = instance.engine.voice(send.to());
    let fits = target.is_some_and(|target| u32::from(voice.channels().count()) == from && u32::from(target.channels().count()) == into);
    if !fits {
        return Ok(Answer::new(S_OK));
    }
    let gains = send.matrix().ok_or(Halt::Refused(VoiceCase::DefaultMatrix.into()))?.gains();
    put(&mut view.guest, out, &number_bytes(gains))
}

/// IXAudio2MasteringVoice::GetChannelMask — チャンネルの数の既定の話者の配置。
///
/// # 契約
/// - 後: 配置の語を書いて S_OK @test(prop_queries_answer)
///
/// # Errors
///
/// 声でないか、既定の配置を測っていないチャンネルの数なら [`Halt::Refused`]、書けなければ [`Halt::Fault`]。
pub fn get_channel_mask(mut view: Looking<'_>, (VoiceRef(this), out): (VoiceRef, Va)) -> Result<Answer, Halt> {
    let (_, voice) = found(view.engines, view.voices, this)?;
    let mask = crate::format::mask_of(voice.channels()).ok_or(Halt::Refused(VoiceCase::DefaultMatrix.into()))?;
    view.guest.write(out, &mask.to_le_bytes())?;
    Ok(Answer::new(S_OK))
}

/// ソース声の XAUDIO2_VOICE_STATE を書く。
fn state_of(view: &mut Looking<'_>, this: u32, (out, flags): (Va, u32)) -> Result<Answer, Halt> {
    let (_, voice) = found(view.engines, view.voices, this)?;
    let queue = voice.source().ok_or(Halt::Refused(VoiceCase::NotVoice.into()))?.queue();
    let mut bytes = word_bytes(&[queue.current().0, queue.queued()]);
    if flags & NO_PLAYED == 0 {
        bytes.extend_from_slice(&queue.played().to_le_bytes());
    }
    put(&mut view.guest, out, &bytes)
}

/// IXAudio2SourceVoice::GetState — XAUDIO2_VOICE_STATE。
///
/// # 契約
/// - 後: S_OK。XAUDIO2_VOICE_NOSAMPLESPLAYED なら標本の数を書かない @test(prop_queries_answer)
///
/// # Errors
///
/// ソース声でなければ [`Halt::Refused`]、書けなければ [`Halt::Fault`]。
pub fn get_state(mut view: Looking<'_>, (VoiceRef(this), out, StateFlags(flags)): (VoiceRef, Va, StateFlags)) -> Result<Answer, Halt> {
    state_of(&mut view, this, (out, flags))
}

/// IXAudio2SourceVoice::GetState (2.7) — 旗の引数は無く、常に標本の数まで書く。
///
/// # 契約
/// - 後: S_OK @test(prop_queries_answer)
///
/// # Errors
///
/// ソース声でなければ [`Halt::Refused`]、書けなければ [`Halt::Fault`]。
pub fn get_legacy_state(mut view: Looking<'_>, (VoiceRef(this), out): (VoiceRef, Va)) -> Result<Answer, Halt> {
    state_of(&mut view, this, (out, 0))
}

/// IXAudio2SourceVoice::GetFrequencyRatio — 使っている比。比を変えられない声では何も書かない。
///
/// # 契約
/// - 後: S_OK @test(prop_queries_answer)
///
/// # Errors
///
/// ソース声でなければ [`Halt::Refused`]、書けなければ [`Halt::Fault`]。
pub fn get_frequency_ratio(mut view: Looking<'_>, (VoiceRef(this), out): (VoiceRef, Va)) -> Result<Answer, Halt> {
    let (_, voice) = found(view.engines, view.voices, this)?;
    let source = voice.source().ok_or(Halt::Refused(VoiceCase::NotVoice.into()))?;
    if voice.flags() & NO_RATIO != 0 {
        return Ok(Answer::new(S_OK));
    }
    put(&mut view.guest, out, &source.ratio().value().to_le_bytes())
}

/// IXAudio2Voice::GetEffectState — 番号の効果が無ければ、出力先を残す。
///
/// # 契約
/// - 後: S_OK @test(prop_queries_answer)
///
/// # Errors
///
/// 声でなければ [`Halt::Refused`]、書けなければ [`Halt::Fault`]。
pub fn get_effect_state(mut view: Looking<'_>, (VoiceRef(this), EffectIndex(index), out): (VoiceRef, EffectIndex, Va)) -> Result<Answer, Halt> {
    let (_, voice) = found(view.engines, view.voices, this)?;
    match voice.rack().enabled(index) {
        Some(on) => put(&mut view.guest, out, &u32::from(on).to_le_bytes()),
        None => Ok(Answer::new(S_OK)),
    }
}
