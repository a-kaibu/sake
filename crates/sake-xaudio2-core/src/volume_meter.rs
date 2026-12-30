//! 音量メーター (CreateAudioVolumeMeter) の COM のメソッド。IXAPO と IXAPOParameters は別のポインタで、参照の数は共通。
//! オブジェクトを作ることと放すこと (QueryInterface・AddRef・Release) は `sake` の COM の道具を使う側が持つ。値の計算は [`crate::meter`]。

use sake_core::end::Broken;
use sake_num::host_len;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{ComObject, Param};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::meter::{Asked, Level, Locked, Meter, Unreadable, lockable};
use crate::xapo::Interleaved;

pub use self::formats::{FormatSupport, Handing, Registration, Request, Writing};

mod formats;
#[cfg(test)]
mod tests;

sake_core::cases! {
    /// 音量メーターの、扱わない使い方。
    MeterCase {
        MeterFormat = "音量メーターに尋ねる、Windows で測っていない形式",
        MeterUnlocked = "lock していない音量メーターの値 (実機は落ちる)",
        MeterChannels = "lock したより多いチャンネルの音量メーターの値 (実機は初期化していないメモリを返す)",
    }
}

/// S_OK。
const S_OK: u32 = 0;
/// XAPO_E_FORMAT_UNSUPPORTED。
const UNSUPPORTED_FORMAT: u32 = 0x8897_0001;

/// 覚えている一つの音量メーター。
#[derive(Debug, Save)]
pub struct Held {
    /// 状態。
    pub meter: Meter,
    /// IXAPOParameters の番地。
    pub parameters: u32,
}

/// プロセスの音量メーター。
#[derive(Debug, Default, Save)]
pub struct Meters {
    /// IXAPO の番地ごとの状態。
    held: BTreeMap<u32, Held>,
    /// IXAPOParameters の番地から IXAPO の番地。
    faces: BTreeMap<u32, u32>,
}

/// 一つの音量メーターの二つの面の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Faces {
    /// IXAPO。
    pub meter: u32,
    /// IXAPOParameters。
    pub parameters: u32,
}

/// 音量メーターのメソッドの借りるもの。
pub struct Calls<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 音量メーター。
    pub meters: &'a mut Meters,
}

impl Meters {
    /// 面が `faces` の新しい音量メーターを覚える。
    ///
    /// # 契約
    /// - 後: どちらの番地からもその音量メーターを引ける @test(prop_both_faces_find_the_meter)
    pub fn insert(&mut self, faces: Faces) {
        let Faces { meter, parameters } = faces;
        self.held.insert(meter, Held { meter: Meter::new(), parameters });
        self.faces.insert(parameters, meter);
    }

    /// `object` が音量メーターの IXAPO か。
    #[must_use]
    pub fn contains(&self, object: u32) -> bool {
        self.held.contains_key(&object)
    }

    /// どちらかの面 `this` の音量メーターの IXAPO の番地。
    ///
    /// # Errors
    ///
    /// 音量メーターでなければ [`Halt::Broken`]。
    pub fn owner(&self, this: u32) -> Result<u32, Halt> {
        if self.held.contains_key(&this) {
            return Ok(this);
        }
        self.faces.get(&this).copied().ok_or(Halt::Broken(Broken::State("XAudio2 の音量メーターでないポインタ")))
    }

    /// 面 `this` の音量メーター。
    ///
    /// # Errors
    ///
    /// 音量メーターでなければ [`Halt::Broken`]。
    pub fn held(&mut self, this: u32) -> Result<&mut Held, Halt> {
        let object = self.owner(this)?;
        self.held.get_mut(&object).ok_or(Halt::Broken(Broken::State("XAudio2 の音量メーターが無い")))
    }

    /// IXAPO が `object` の音量メーターを忘れて、IXAPOParameters の番地を返す。
    ///
    /// # 契約
    /// - 後: どちらの番地からも引けない @test(prop_both_faces_find_the_meter)
    pub fn remove(&mut self, object: u32) -> Option<u32> {
        let held = self.held.remove(&object)?;
        self.faces.remove(&held.parameters);
        Some(held.parameters)
    }
}

/// Initialize と SetParameters。音量メーターに設定は無く、渡した値は使わない。
///
/// # 契約
/// - 後: S_OK @test(prop_methods_answer_for_both_faces) @test(sake::guests xaudiometer::the_default_host_matches_windows)
///
/// # Errors
///
/// 音量メーターでなければ [`Halt::Broken`]。
pub fn ignore_settings(calls: Calls<'_>, (this, _data, _size): (ComObject, Va, Param)) -> Result<Answer, Halt> {
    calls.meters.owner(this.0)?;
    Ok(Answer::new(S_OK))
}

/// Reset。
///
/// # 契約
/// - 後: 値を 0 にして S_OK @test(prop_methods_answer_for_both_faces) @test(sake::guests xaudiometer::the_default_host_matches_windows)
///
/// # Errors
///
/// 音量メーターでなければ [`Halt::Broken`]。
pub fn reset(calls: Calls<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    calls.meters.held(this.0)?.meter.reset();
    Ok(Answer::new(S_OK))
}

/// 番地の XAPO_LOCKFORPROCESS_BUFFER_PARAMETERS の形式と最大の拍数。
fn locking_at(guest: &mut Guest<'_>, at: Va) -> Result<(Asked, u32), Halt> {
    let [format, frames] = guest.words(at)?;
    Ok((formats::asked_at(guest, Va::new(format))?, frames))
}

/// LockForProcess。入力と出力の先頭だけを見る。
///
/// # 契約
/// - 後: 入力と出力の形式が同じ単精度なら lock して S_OK、他は XAPO_E_FORMAT_UNSUPPORTED @test(prop_lock_takes_only_matching_formats) @test(sake::guests xaudiometer::the_default_host_matches_windows)
///
/// # Errors
///
/// 音量メーターでなければ [`Halt::Broken`]、読めなければ [`Halt::Fault`]。
pub fn lock_for_process(mut calls: Calls<'_>, (this, _inputs, input, _outputs, output): (ComObject, Param, Va, Param, Va)) -> Result<Answer, Halt> {
    calls.meters.owner(this.0)?;
    let (asked, frames) = locking_at(&mut calls.guest, input)?;
    let (made, _) = locking_at(&mut calls.guest, output)?;
    if !lockable(asked, made) {
        return Ok(Answer::new(UNSUPPORTED_FORMAT));
    }
    calls.meters.held(this.0)?.meter.lock(Locked { channels: asked.channels, frames });
    Ok(Answer::new(S_OK))
}

/// UnlockForProcess。
///
/// # 契約
/// - 後: lock を外して S_OK @test(prop_methods_answer_for_both_faces) @test(sake::guests xaudiometer::the_default_host_matches_windows)
///
/// # Errors
///
/// 音量メーターでなければ [`Halt::Broken`]。
pub fn unlock_for_process(calls: Calls<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    calls.meters.held(this.0)?.meter.unlock();
    Ok(Answer::new(S_OK))
}

/// Process。標本は写さず、出力の旗と拍数に入力のものを書く。無音の旗か無効なら値は 0。
///
/// # 契約
/// - 拒む: lock していない音量メーター
/// - 後: 出力の旗と拍数を書き、有効で無音でなければ標本から値を測って S_OK @test(prop_process_passes_the_flags_on) @test(sake::guests xaudiometer::the_default_host_matches_windows)
///
/// # Errors
///
/// 拒むものは [`Halt::Refused`]、触れられなければ [`Halt::Fault`]。
pub fn process(mut calls: Calls<'_>, (this, _inputs, input, _outputs, output, Param(enabled)): (ComObject, Param, Va, Param, Va, Param)) -> Result<Answer, Halt> {
    let Some(locked) = calls.meters.held(this.0)?.meter.locked() else { return Err(Halt::Refused(MeterCase::MeterUnlocked.into())) };
    let [data, flags, frames] = calls.guest.words(input)?;
    let told: Vec<u8> = [flags, frames].iter().flat_map(|word| word.to_le_bytes()).collect();
    calls.guest.write(output.wrapping_add(4), &told)?;
    let samples = if enabled == 0 || flags == 0 {
        None
    } else {
        let size = Interleaved { frames, channels: locked.channels }.bytes().ok_or(Halt::Broken(Broken::State("XAudio2 の一拍が大きすぎる")))?;
        Some(calls.guest.read_vec(Va::new(data), host_len(size))?)
    };
    calls.meters.held(this.0)?.meter.process(samples.as_deref());
    Ok(Answer::new(S_OK))
}

/// CalcInputFrames と CalcOutputFrames。拍の数は変わらない。
///
/// # 契約
/// - 後: 渡した拍の数 @test(prop_methods_answer_for_both_faces) @test(sake::guests xaudiometer::the_default_host_matches_windows)
///
/// # Errors
///
/// 音量メーターでなければ [`Halt::Broken`]。
pub fn calc_frames(calls: Calls<'_>, (this, Param(frames)): (ComObject, Param)) -> Result<Answer, Halt> {
    calls.meters.owner(this.0)?;
    Ok(Answer::new(frames))
}

/// GetParameters。XAUDIO2FX_VOLUMEMETER_LEVELS の欄の番地へチャンネルごとの値を書く。NULL の欄は飛ばす。大きさは見ない。
///
/// # 契約
/// - 拒む: lock していないか、lock したより多いチャンネル
/// - 後: ピークと実効値の欄にチャンネルごとの値を書いて S_OK @test(prop_process_passes_the_flags_on) @test(sake::guests xaudiometer::the_default_host_matches_windows)
///
/// # Errors
///
/// 拒むものは [`Halt::Refused`]、触れられなければ [`Halt::Fault`]。
pub fn get_parameters(mut calls: Calls<'_>, (this, data, _size): (ComObject, Va, Param)) -> Result<Answer, Halt> {
    let [peaks, roots, channels] = calls.guest.words(data)?;
    let levels: Vec<Level> = match calls.meters.held(this.0)?.meter.levels(channels) {
        Ok(levels) => levels.to_vec(),
        Err(Unreadable::Unlocked) => return Err(Halt::Refused(MeterCase::MeterUnlocked.into())),
        Err(Unreadable::TooMany) => return Err(Halt::Refused(MeterCase::MeterChannels.into())),
    };
    let tables: [(u32, Vec<u32>); 2] = [(peaks, levels.iter().map(|level| level.peak).collect()), (roots, levels.iter().map(|level| level.rms).collect())];
    for (to, words) in tables {
        if to != 0 {
            let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
            calls.guest.write(Va::new(to), &bytes)?;
        }
    }
    Ok(Answer::new(S_OK))
}
