//! 音量・左右・周波数を尋ね、音量と左右を変える方法。

use sake_save::Save;
use sake_winapi::args::{ComObject, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Buffers, buffer, put, resolve};
use crate::access::{Control, controllable};
use crate::gain;
use crate::object::Kind;
use crate::result::{DS_OK, DSERR_CONTROLUNAVAIL, E_INVALIDARG};
use crate::state::Buffer;

/// 再生中の出力を今の時刻まで進める頼み。水準を変える前の分は、前の水準で鳴らす。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Advance(
    /// バッファのオブジェクト。
    pub u32,
);

impl Ask for Advance {
    type Reply = ();
}

/// 制御 `control` の今の値を `out` に書く。
///
/// # Errors
///
/// バッファでないオブジェクトか、書けない出力先なら拒む。
///
/// # 契約
/// - 後: 出力先が NULL なら E_INVALIDARG、制御の旗が無ければ触れずに DSERR_CONTROLUNAVAIL、他は値を書いて DS_OK @test(prop_controls_are_read_back) @test(sake::guests dsdup8::the_default_host_matches_windows)
fn read_control(mut view: Buffers<'_>, (this, out): (ComObject, Va), control: Control) -> Result<Answer, Halt> {
    let buffer = buffer(view.objects, this.0)?;
    if out.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    if !controllable(buffer.flags, control) {
        return Ok(Answer::new(DSERR_CONTROLUNAVAIL));
    }
    let value = match control {
        Control::Volume => buffer.volume.to_le_bytes(),
        Control::Pan => buffer.pan.to_le_bytes(),
        Control::Frequency => buffer.frequency().to_le_bytes(),
    };
    put(&mut view.guest, out, &value)?;
    Ok(Answer::new(DS_OK))
}

/// GetVolume — 音量 (100 分の 1 デシベル)。
///
/// # Errors
///
/// バッファでないオブジェクトか、書けない出力先なら拒む。
///
/// # 契約
/// - 後: 音量を書いて DS_OK、出力先が NULL なら E_INVALIDARG @test(prop_controls_are_read_back) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)。制御の旗の無いバッファは出力に触れずに DSERR_CONTROLUNAVAIL @test(sake::guests dsdup8::the_default_host_matches_windows)
pub fn get_volume(view: Buffers<'_>, args: (ComObject, Va)) -> Result<Answer, Halt> {
    read_control(view, args, Control::Volume)
}

/// GetPan — パン。
///
/// # Errors
///
/// バッファでないオブジェクトか、書けない出力先なら拒む。
///
/// # 契約
/// - 後: パンを書いて DS_OK、出力先が NULL なら E_INVALIDARG @test(prop_controls_are_read_back) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)。制御の旗の無いバッファは出力に触れずに DSERR_CONTROLUNAVAIL @test(sake::guests dsdup8::the_default_host_matches_windows)
pub fn get_pan(view: Buffers<'_>, args: (ComObject, Va)) -> Result<Answer, Halt> {
    read_control(view, args, Control::Pan)
}

/// GetFrequency — 実機: 0 のときは元の rate を返す (dsound.golden の freq-after)。
///
/// # Errors
///
/// バッファでないオブジェクトか、書けない出力先なら拒む。
///
/// # 契約
/// - 後: 再生の周波数を書いて DS_OK、出力先が NULL なら E_INVALIDARG @test(prop_controls_are_read_back) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)。制御の旗の無いバッファ (一次バッファは持てない) は出力に触れずに DSERR_CONTROLUNAVAIL @test(sake::guests dsdesc::the_default_host_matches_windows) @test(sake::guests dsdup8::the_default_host_matches_windows)
pub fn get_frequency(view: Buffers<'_>, args: (ComObject, Va)) -> Result<Answer, Halt> {
    read_control(view, args, Control::Frequency)
}

/// バッファの符号つきの水準。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Level {
    /// 音量 (0 から -10000)。
    Volume,
    /// パン (±10000)。
    Pan,
}

/// 出力を進めた後で書く水準。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Change {
    /// バッファのオブジェクト。
    target: u32,
    /// 変える水準。
    level: Level,
    /// 新しい値。
    value: i32,
}

/// 範囲と制御の旗を確かめて、出力を進めるよう頼む。実機は範囲の外を E_INVALIDARG で断る (dsound.golden)。
fn request(view: &Buffers<'_>, this: ComObject, level: Level, value: Number) -> Result<Step<Advance, Change>, Halt> {
    let value = i32::from_le_bytes(value.0.to_le_bytes());
    let (range, control) = match level {
        Level::Volume => (-10000..=0, Control::Volume),
        Level::Pan => (-10000..=10000, Control::Pan),
    };
    if !range.contains(&value) {
        return Ok(Step::Done(Answer::new(E_INVALIDARG)));
    }
    if !controllable(buffer(view.objects, this.0)?.flags, control) {
        return Ok(Step::Done(Answer::new(DSERR_CONTROLUNAVAIL)));
    }
    let target = resolve(view.objects, this.0)?;
    Ok(Step::Ask(Advance(target), Change { target, level, value }))
}

/// 水準を覚える。一次バッファの音量は [`gain::primary_volume`] の段へ丸める (dsoundrandom.golden)。
fn apply(view: Buffers<'_>, Change { target, level, value }: Change) -> Result<Step<Advance, Change>, Halt> {
    let Some(Kind::Buffer(buffer)) = view.objects.get_mut(&target).map(|object| &mut object.kind) else {
        return Err(Halt::Broken(sake_core::end::Broken::State("出力を進めた音のバッファが無い")));
    };
    store(buffer, level, value);
    Ok(Step::Done(Answer::new(DS_OK)))
}

/// 水準を書く。
fn store(buffer: &mut Buffer, level: Level, value: i32) {
    match level {
        Level::Volume if buffer.primary.is_some() => buffer.volume = gain::primary_volume(value),
        Level::Volume => buffer.volume = value,
        Level::Pan => buffer.pan = value,
    }
}

/// 水準を変える方法。始めだけが水準ごとに違う。
macro_rules! level {
    ($(#[$doc:meta])* $name:ident, $level:expr) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = (ComObject, Number);
            type State<'a> = Buffers<'a>;
            type Ask = Advance;
            type Next = Change;

            fn start(view: Buffers<'_>, (this, value): Self::Args) -> Result<Step<Advance, Change>, Halt> {
                request(&view, this, $level, value)
            }

            fn resume(view: Buffers<'_>, next: Change, (): ()) -> Result<Step<Advance, Change>, Halt> {
                apply(view, next)
            }
        }
    };
}

level!(
    /// `SetVolume` — 実機: 0 から -10000。正も -10000 より下も E_INVALIDARG (dsound.golden)。
    ///
    /// # 契約
    /// - 拒む: バッファでないオブジェクト @test(prop_only_buffers_answer)
    /// - 後: 範囲の内なら出力を今まで進めてから覚えて DS_OK、外は E_INVALIDARG、制御の旗が無ければ DSERR_CONTROLUNAVAIL @test(prop_levels_are_stored_after_the_output_advances) @test(sake::dsound dsound::the_dsound_scenario_matches_windows) @test(sake::guests dsdup8::the_default_host_matches_windows)
    SetVolume,
    Level::Volume
);

level!(
    /// `SetPan` — 実機: ±10000 の内。外は E_INVALIDARG (dsound.golden の setpan-over)。
    ///
    /// # 契約
    /// - 拒む: バッファでないオブジェクト @test(prop_only_buffers_answer)
    /// - 後: 範囲の内なら出力を今まで進めてから覚えて DS_OK、外は E_INVALIDARG、制御の旗が無ければ DSERR_CONTROLUNAVAIL @test(prop_levels_are_stored_after_the_output_advances) @test(sake::dsound dsound::the_dsound_scenario_matches_windows) @test(sake::guests dsdup8::the_default_host_matches_windows)
    SetPan,
    Level::Pan
);
