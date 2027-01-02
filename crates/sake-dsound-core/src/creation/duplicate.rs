//! DuplicateSoundBuffer — 二次バッファを別のオブジェクトとして複写する (実機の行列 dsound.golden)。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::error::WinError;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::buffer::{face_of, give};
use super::{Shape, new_buffer, place};
use crate::cases::DsoundCase;
use crate::com::{Lifecycle, kind_of};
use crate::device::{Devices, ready_device};
use crate::object::Kind;
use crate::result::{DS_OK, DSERR_INVALIDCALL, E_INVALIDARG};
use crate::state::Buffer;

/// 扱わない使い方の失敗。
fn refused(case: DsoundCase) -> Halt {
    Halt::Refused(case.into())
}

/// 複製の区画を作った後の一手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Copying {
    /// 写すバッファ。
    pub source: u32,
    /// 番地を書く先。
    pub out: WordOut,
}

/// 写すバッファ `source` の、音量・左右・周波数と中身を持つ先頭位置の別のバッファ。
///
/// # Errors
///
/// バッファでなければ拒む。
///
/// # 契約
/// - 後: PCM を共有し、通知先・再生位置・出力は持たない @test(prop_a_copy_shares_the_sound) @test(sake::guests dsdup8::the_default_host_matches_windows)
pub fn copy_of(view: &Devices<'_>, source: u32) -> Result<Buffer, Halt> {
    let Kind::Buffer(buffer) = kind_of(view.objects, source)? else { return Err(refused(DsoundCase::DuplicateNonBuffer)) };
    let shape = Shape { version: buffer.version, flags: buffer.flags, bytes: buffer.bytes, wave: buffer.wave.clone(), primary: buffer.primary, memory: buffer.memory, fallback: buffer.fallback };
    Ok(Buffer { volume: buffer.volume, pan: buffer.pan, freq: buffer.freq, ..new_buffer(shape) })
}

/// `DuplicateSoundBuffer` — 二次バッファを別のオブジェクトとして複写する。
///
/// # 契約
/// - 拒む: 装置・バッファでない、書けない出力先なら `Halt` @test(prop_a_copy_shares_the_sound)
/// - 後: NULL のバッファは出力に触れずに E_INVALIDARG @test(sake::guests comdsound::the_default_host_matches_windows)。一次バッファは DSERR_INVALIDCALL @test(sake::guests dsoundrandom::the_default_host_matches_windows)。他は版の表の別のバッファを作って DS_OK と最後のエラー ERROR_SXS_KEY_NOT_FOUND @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
pub struct DuplicateSoundBuffer;

impl Operation for DuplicateSoundBuffer {
    type Args = (ComObject, ComObject, WordOut);
    type State<'a> = Devices<'a>;
    type Ask = Lifecycle;
    type Next = Copying;

    fn start(view: Devices<'_>, (this, buf, out): Self::Args) -> Result<Step<Lifecycle, Copying>, Halt> {
        if let Err(answer) = ready_device(view.objects, this.0)? {
            return Ok(Step::Done(Answer::new(answer)));
        }
        if out.at().get() == 0 || buf.0 == 0 {
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        let source = crate::buffer::resolve(view.objects, buf.0)?;
        let Kind::Buffer(buffer) = kind_of(view.objects, source)? else { return Err(refused(DsoundCase::DuplicateNonBuffer)) };
        if buffer.primary.is_some() {
            return Ok(Step::Done(Answer::new(DSERR_INVALIDCALL)));
        }
        let face = face_of(buffer.version, false);
        Ok(Step::Ask(Lifecycle::New(face), Copying { source, out }))
    }

    fn resume(mut view: Devices<'_>, Copying { source, out }: Copying, address: u32) -> Result<Step<Lifecycle, Copying>, Halt> {
        let buffer = copy_of(&view, source)?;
        place(view.objects, address, buffer);
        give(&mut view, out, address)?;
        Ok(Step::Done(Answer::fail(WinError::SXS_KEY_NOT_FOUND, DS_OK)))
    }
}
