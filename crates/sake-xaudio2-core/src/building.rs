//! 声の効果の列を作る、外す時の、ゲストのメモリの読み書きと、効果の呼び出しの引数。呼ぶ順は [`crate::effects`] が決め、呼び出し
//! そのものは呼ぶ側が行う。

use core::num::NonZeroU32;

use sake_num::{Absent, OrAbsent as _, guid};
use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::effects::{Answer, Call, Change, Done, Face, Object};
use crate::engine::Engine;
use crate::rack::Rack;
use crate::units::{Channels, Rate};
use crate::volume_meter::Meters;
use crate::voice::{Kind, Voice};
use crate::xapo::{Block, descriptor_bytes, descriptors, float_format, succeeded};

/// 列の長さの上限。測った範囲より長い列は扱わない。
pub const LONGEST: u32 = 32;
/// 効果を呼ぶための作業場の大きさ。
pub const SCRATCH: u32 = 80;
/// 作業場の中の、問い合わせる IID。
const IID_AT: u32 = 0;
/// 作業場の中の、出力先の番地。
const OUT_AT: u32 = 16;
/// 作業場の中の WAVEFORMATEXTENSIBLE。
const FORMAT_AT: u32 = 20;
/// 作業場の中の、入力の XAPO_LOCKFORPROCESS_BUFFER_PARAMETERS。
const LOCK_IN_AT: u32 = 60;
/// 作業場の中の、出力の XAPO_LOCKFORPROCESS_BUFFER_PARAMETERS。
const LOCK_OUT_AT: u32 = 68;
/// IID_IXAPO。
const IID_IXAPO: [u8; 16] = guid(0xA410_B984_9839_4819_A0BE_2856_AE6B_3ADB);
/// IID_IXAPOParameters。
const IID_IXAPOPARAMETERS: [u8; 16] = guid(0x26D9_5C66_80F2_499A_AD54_5AE7_F01C_6D98);

sake_core::cases! {
    /// 効果の列の、扱わない使い方。
    BuildCase {
        EffectChain = "32 個を超える効果の列",
        EffectChannels = "チャンネルの数を変える効果",
    }
}

/// 列を作り終えた後で行うこと。
#[derive(Clone, Debug, Save)]
pub enum After {
    /// 作る声を足し、出力先に書く。
    Create {
        /// 出力先。
        out: u32,
        /// 作る声。
        voice: Box<Voice>,
    },
    /// SetEffectChain。
    Set,
    /// DestroyVoice。
    Destroy,
    /// エンジンの最後の Release。
    Release,
}

/// 作っている途中の効果の列。
#[derive(Clone, Debug, Save)]
pub struct Build {
    /// エンジン。
    pub engine: u32,
    /// 声の番地。作る声なら、作る区画の番地。
    pub voice: u32,
    /// 呼ぶ順。
    pub change: Change,
    /// 新しい列の、初めに掛けるか。
    pub enabled: Vec<bool>,
    /// 呼び出しに渡す作業場。
    pub scratch: Block,
    /// 声のチャンネルの数。
    pub channels: Channels,
    /// 効果の扱う周波数。
    pub rate: u32,
    /// 一拍の標本の数。
    pub frames: u32,
    /// 終えた後。
    pub after: After,
}

/// ゲストから読んだ、効果の列の記述。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Listed {
    /// 効果の番地 (NULL は `None`)。
    pub effects: Vec<Option<Object>>,
    /// 初めに掛けるか。
    pub enabled: Vec<bool>,
}

/// [`listed`] の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reading {
    /// 数が 0 の列。
    Empty,
    /// Windows が断る列。
    Refused,
    /// 列。
    Chain(Listed),
}

/// `chain` の XAUDIO2_EFFECT_CHAIN を読む。出力のチャンネルの数は `channels` でなければならない。
///
/// # 契約
/// - 後: 数が 0 なら Empty、`channels` と違う出力の音量メーターがあれば Refused @test(prop_chain_is_read)
///
/// # Errors
///
/// 読めない番地は [`Halt::Fault`]、長すぎる列とチャンネルの数を変える効果は [`Halt::Refused`]。
pub fn listed(mut guest: Guest<'_>, meters: &Meters, chain: Va, channels: u16) -> Result<Reading, Halt> {
    let [count, first] = guest.words::<2>(chain)?;
    if count == 0 {
        return Ok(Reading::Empty);
    }
    if count > LONGEST {
        return Err(Halt::Refused(BuildCase::EffectChain.into()));
    }
    let len = usize::try_from(descriptor_bytes(count)).map_err(|_| Halt::Refused(BuildCase::EffectChain.into()))?;
    let bytes = guest.read_vec(Va::new(first), len)?;
    let mut listed = Listed { effects: Vec::new(), enabled: Vec::new() };
    for [effect, enabled, outputs] in descriptors(&bytes) {
        if outputs != u32::from(channels) {
            // 音量メーターはチャンネルの数を変えられず、Windows は列を断る (guest/xaudiometer.golden の source.mono)。
            if meters.contains(effect) {
                return Ok(Reading::Refused);
            }
            return Err(Halt::Refused(BuildCase::EffectChannels.into()));
        }
        listed.effects.push(NonZeroU32::new(effect).map(Object));
        listed.enabled.push(enabled != 0);
    }
    Ok(Reading::Chain(listed))
}

/// 声の効果の扱う周波数: 混ぜる声と主の声は自分の周波数、ソース声は出力先の周波数 (周波数の変換の後の標本を扱う。
/// guest/xaudiofx.golden の converted)。送り先の無いソース声は自分の周波数。
///
/// # 契約
/// - 後: 上の周波数 @test(prop_effects_run_at_the_target_rate)
#[must_use]
pub fn effect_rate(engine: &Engine, voice: &Voice) -> u32 {
    let rate = match voice.kind() {
        Kind::Source(source) => {
            let target = voice.sends().first().and_then(|send| engine.voice(send.to())).map(Voice::rate);
            target.absent(Absent::Omitted, source.format().rate())
        }
        Kind::Submix { .. } | Kind::Master => voice.rate(),
    };
    rate.hertz()
}

/// 効果の扱う周波数 `rate` の一拍の標本の数。周波数の無い列 (新しい効果の無い列) は 0。
///
/// # 契約
/// - 後: 周波数が 0 なら 0 @test(prop_effects_run_at_the_target_rate)
#[must_use]
pub const fn frames_at(engine: &Engine, rate: u32) -> u32 {
    match Rate::new(rate) {
        Some(rate) => engine.quantum().frames(rate).0,
        None => 0,
    }
}

/// ゲストの効果の呼び出し一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invoke {
    /// 呼ぶ COM のオブジェクト。
    pub object: u32,
    /// 仮想関数の表の中の番号。
    pub slot: u32,
    /// `this` の後の引数。
    pub args: Vec<u32>,
}

/// 呼び出し `call` の引数を作業場に用意して、呼ぶものを返す。
///
/// # 契約
/// - 後: 呼び出しごとの表の番号と引数 @test(prop_calls_are_prepared_and_answered)
///
/// # Errors
///
/// 書けない作業場は [`Halt::Fault`]。
pub fn prepare(mut guest: Guest<'_>, build: &Build, call: Call) -> Result<Invoke, Halt> {
    let scratch = build.scratch;
    let (on, slot, args) = match call {
        Call::Query { on, face } => {
            let iid = match face {
                Face::Effect => IID_IXAPO,
                Face::Parameters => IID_IXAPOPARAMETERS,
            };
            guest.write(Va::new(scratch.at(IID_AT)), &iid)?;
            guest.write(Va::new(scratch.at(OUT_AT)), &0u32.to_le_bytes())?;
            (on, 0, vec![scratch.at(IID_AT), scratch.at(OUT_AT)])
        }
        Call::Properties { on } => {
            guest.write(Va::new(scratch.at(OUT_AT)), &0u32.to_le_bytes())?;
            (on, 3, vec![scratch.at(OUT_AT)])
        }
        Call::Release { on } => (on, 2, Vec::new()),
        Call::Lock { on, .. } => {
            let format = float_format(build.channels, build.rate);
            let mut locks = [0; 8];
            let (first, second) = locks.split_at_mut(4);
            first.copy_from_slice(&scratch.at(FORMAT_AT).to_le_bytes());
            second.copy_from_slice(&build.frames.to_le_bytes());
            for (at, bytes) in [(FORMAT_AT, format.as_slice()), (LOCK_IN_AT, locks.as_slice()), (LOCK_OUT_AT, locks.as_slice())] {
                guest.write(Va::new(scratch.at(at)), bytes)?;
            }
            (on, 8, vec![1, scratch.at(LOCK_IN_AT), 1, scratch.at(LOCK_OUT_AT)])
        }
        Call::Unlock { on } => (on, 9, Vec::new()),
        Call::Reset { on } => (on, 7, Vec::new()),
    };
    Ok(Invoke { object: on.0.get(), slot, args })
}

/// 呼び出し `call` が `result` を返した時の答えと、呼ぶ側がヒープへ返すブロック (GetRegistrationProperties の登録の情報)。
///
/// # 契約
/// - 後: 問い合わせは作業場の出力先を、他は返り値を答える @test(prop_calls_are_prepared_and_answered)
///
/// # Errors
///
/// 読めない作業場は [`Halt::Fault`]。
pub fn answered(mut guest: Guest<'_>, build: &Build, call: Call, result: u32) -> Result<(Answer, Option<u32>), Halt> {
    Ok(match call {
        Call::Query { .. } => {
            let found = u32::from_le_bytes(guest.read::<4>(Va::new(build.scratch.at(OUT_AT)))?);
            let answer = match NonZeroU32::new(found) {
                Some(found) if succeeded(result) => Answer::Found(Object(found)),
                Some(_) | None => Answer::Missing,
            };
            (answer, None)
        }
        Call::Properties { .. } => {
            let block = u32::from_le_bytes(guest.read::<4>(Va::new(build.scratch.at(OUT_AT)))?);
            (Answer::Status(result), (succeeded(result) && block != 0).then_some(block))
        }
        Call::Release { .. } | Call::Lock { .. } | Call::Unlock { .. } | Call::Reset { .. } => (Answer::Status(result), None),
    })
}

/// 呼び終えた順の結果 `done` で声に置く効果の列。断ったなら前の列のまま (`None`)。
///
/// # 契約
/// - 後: 作れたら開いた効果と初めの有効、失敗なら空 @test(prop_calls_are_prepared_and_answered)
#[must_use]
pub fn rack_after(done: &Done, enabled: Vec<bool>) -> Option<Rack> {
    match done {
        Done::Built(opened) => Some(Rack::new(opened.iter().copied().zip(enabled))),
        Done::Refused => None,
        Done::Failed(_) => Some(Rack::default()),
    }
}

#[cfg(test)]
mod tests;
